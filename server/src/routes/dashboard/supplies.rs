//! Supplies in the dashboard (e.g. spindles sold at the yard):
//!   GET /sites/{site}/supplies          → { supplies: [...], stripeConfigured }
//!   PUT /sites/{site}/supplies/{slug}   { supply: { name, description, images, specs, unit, priceCents,
//!                                         maxQuantity?, pickupAddress, active } } → { supply }
//! Saving keeps its Stripe product and price (tax added on top) in step.

use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;

use super::store::{currency_of, main_image};
use super::{site_for, DashboardConfig, SignedIn};
use crate::content::{get_document, list_documents, upsert_document, DocType, DocumentKey, DocumentLookup, SITE_KEY};
use crate::dashboard::stripe::Stripe;
use crate::dashboard::supplies::{build_supply, sync, SupplyInput};
use crate::routes::error::ApiError;

pub async fn list(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let supplies = list_documents(&pool, &tenant, DocType::Supply).await?;
    Ok(HttpResponse::Ok().json(json!({ "supplies": supplies, "stripeConfigured": stripe.account(&tenant).is_some() })))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveRequest {
    supply: SupplyInput,
}

#[tracing::instrument(name = "Save supply", skip(user, path, body, pool, stripe, config), fields(user = %user.username, site = %path.0, supply = %path.1))]
pub async fn save(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String)>,
    body: web::Json<SaveRequest>,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
    config: web::Data<DashboardConfig>,
) -> Result<HttpResponse, ApiError> {
    let (site, slug) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    let slug = DocumentKey::parse(&slug)
        .map_err(|_| ApiError::BadRequest("The web address name must be lowercase letters, numbers and dashes.".into()))?;
    let site_doc = match get_document(&pool, &tenant, DocType::Site, SITE_KEY).await? {
        DocumentLookup::Found(doc) => doc,
        _ => return Err(ApiError::TenantNotFound),
    };
    let existing = match get_document(&pool, &tenant, DocType::Supply, slug.as_ref()).await? {
        DocumentLookup::Found(doc) => Some(doc),
        _ => None,
    };
    let mut doc: Value = build_supply(slug.as_ref(), &body.supply, existing.as_ref(), &currency_of(&site_doc), &config.api_base_url)
        .map_err(ApiError::BadRequest)?;

    // Stripe: needed to sell it online. Save what happened there even if a step failed.
    let account = stripe.account(&tenant).ok_or_else(|| {
        ApiError::BadRequest("Stripe isn't set up for this site yet, so nothing can be sold online. Ask your website administrator to connect it.".into())
    })?;
    let image = main_image(&doc, &site_doc);
    let outcome = sync(&account, &doc, tenant.as_ref(), image.as_deref()).await;
    let (state, failure) = match outcome {
        Ok(state) => (state, None),
        Err((state, e)) => (state, Some(e)),
    };
    doc["stripe"] = serde_json::to_value(&state).expect("stripe state serializes");
    upsert_document(pool.get_ref(), &tenant, DocType::Supply, slug.as_ref(), &doc).await?;
    if let Some(e) = failure {
        tracing::error!(error = %e, "Stripe sync failed part-way");
        return Err(ApiError::Upstream(format!("{e}. Anything that did succeed was saved; try again to finish.")));
    }
    tracing::info!("Supply saved");
    Ok(HttpResponse::Ok().json(json!({ "supply": doc })))
}
