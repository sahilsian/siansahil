//! Print drops in the dashboard:
//!   GET    /sites/{site}/drops           → { drops: [...] } (newest first)
//!   PUT    /sites/{site}/drops/{slug}    { drop: { title, description, artworks } } → { drop }
//!   DELETE /sites/{site}/drops/{slug}

use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;

use super::{site_for, SignedIn};
use crate::content::{
    delete_document, get_document, list_documents, tenant_exists, upsert_document, DocType, DocumentKey, DocumentLookup, TenantId,
};
use crate::dashboard::drops::{build_drop, newest_first, DropInput};
use crate::routes::error::ApiError;

fn parse_slug(raw: &str) -> Result<DocumentKey, ApiError> {
    DocumentKey::parse(raw).map_err(|_| ApiError::BadRequest("The web address name must be lowercase letters, numbers and dashes.".into()))
}

async fn checked_site(pool: &PgPool, user: &crate::dashboard::accounts::User, site: &str) -> Result<TenantId, ApiError> {
    let tenant = site_for(user, site)?;
    if !tenant_exists(pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    Ok(tenant)
}

pub async fn list(SignedIn(user): SignedIn, site: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = checked_site(&pool, &user, &site).await?;
    let mut drops = list_documents(&pool, &tenant, DocType::Drop).await?;
    newest_first(&mut drops);
    Ok(HttpResponse::Ok().json(json!({ "drops": drops })))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveRequest {
    drop: DropInput,
}

#[tracing::instrument(name = "Save drop", skip(user, path, body, pool), fields(user = %user.username, site = %path.0, drop = %path.1))]
pub async fn save(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String)>,
    body: web::Json<SaveRequest>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let (site, slug) = path.into_inner();
    let tenant = checked_site(&pool, &user, &site).await?;
    let slug = parse_slug(&slug)?;
    let existing = match get_document(&pool, &tenant, DocType::Drop, slug.as_ref()).await? {
        DocumentLookup::Found(doc) => Some(doc),
        _ => None,
    };
    let known: Vec<String> = list_documents(&pool, &tenant, DocType::Product)
        .await?
        .iter()
        .filter_map(|p| p["slug"].as_str().map(str::to_string))
        .collect();
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let doc: Value = build_drop(slug.as_ref(), &body.drop, existing.as_ref(), &known, &now).map_err(ApiError::BadRequest)?;
    upsert_document(pool.get_ref(), &tenant, DocType::Drop, slug.as_ref(), &doc).await?;
    tracing::info!(pieces = doc["artworks"].as_array().map_or(0, Vec::len), "Drop saved");
    Ok(HttpResponse::Ok().json(json!({ "drop": doc })))
}

#[tracing::instrument(name = "Delete drop", skip(user, path, pool), fields(user = %user.username, site = %path.0, drop = %path.1))]
pub async fn delete(SignedIn(user): SignedIn, path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let (site, slug) = path.into_inner();
    let tenant = checked_site(&pool, &user, &site).await?;
    let slug = parse_slug(&slug)?;
    if !delete_document(&pool, &tenant, DocType::Drop, slug.as_ref()).await? {
        return Err(ApiError::NotFound("drop", slug.as_ref().into()));
    }
    Ok(HttpResponse::NoContent().finish())
}
