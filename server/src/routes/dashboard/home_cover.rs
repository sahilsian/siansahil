//! The home page's cover: full-screen pictures that take turns (a carousel), with one
//! button, chosen in the dashboard.
//!   PUT /sites/{site}/home-cover  { images: [{ url, width, height, alternativeText? }] } → { cover }
//!   (an empty list removes the cover)
//!
//! Stored on the home page document as `cover: { images, label, to }`. The button's words
//! (`label`, default "Shop my latest print drop") and the pictures' descriptions can then be
//! reworded like any other text on the Home page; `to` (where the button goes) is fixed.

use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;

use super::{site_for, DashboardConfig, SignedIn};
use crate::content::{upsert_document, DocType};
use crate::dashboard::products::{image, ImageInput};
use crate::routes::error::ApiError;

/// The button's words until they're changed.
pub const DEFAULT_LABEL: &str = "Shop my latest print drop";
/// Where the button goes: the prints page.
pub const COVER_LINK: &str = "/prints";
const HOME: &str = "home";
/// Most pictures the cover can take turns showing.
pub const MAX_COVER_IMAGES: usize = 20;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverRequest {
    images: Vec<ImageInput>,
}

#[tracing::instrument(name = "Set home cover", skip(user, site, body, pool, config), fields(user = %user.username, site = %site))]
pub async fn put(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    body: web::Json<CoverRequest>,
    pool: web::Data<PgPool>,
    config: web::Data<DashboardConfig>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let mut tx = pool.begin().await?;
    let current: Option<(Value,)> = sqlx::query_as(
        "SELECT data FROM documents WHERE tenant_id = $1 AND doc_type = $2 AND key = $3 FOR UPDATE",
    )
    .bind(tenant.as_ref())
    .bind(DocType::Page.as_str())
    .bind(HOME)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((mut page,)) = current else {
        return Err(ApiError::NotFound("page", HOME.into()));
    };

    if body.images.len() > MAX_COVER_IMAGES {
        return Err(ApiError::BadRequest(format!("The cover can show at most {MAX_COVER_IMAGES} pictures.")));
    }
    let pictures = body
        .images
        .iter()
        .map(|input| image(input, &config.api_base_url))
        .collect::<Result<Vec<_>, _>>()
        .map_err(ApiError::BadRequest)?;
    if pictures.is_empty() {
        if let Some(fields) = page.as_object_mut() {
            fields.remove("cover");
        }
    } else {
        // Keep the button's words if they were already reworded.
        let label = page["cover"]["label"].as_str().filter(|l| !l.trim().is_empty()).unwrap_or(DEFAULT_LABEL).to_string();
        page["cover"] = json!({ "images": pictures, "label": label, "to": COVER_LINK });
    }
    upsert_document(&mut *tx, &tenant, DocType::Page, HOME, &page).await?;
    tx.commit().await?;
    tracing::info!(pictures = body.images.len(), "Home cover saved");
    Ok(HttpResponse::Ok().json(json!({ "cover": page.get("cover").cloned().unwrap_or(Value::Null) })))
}
