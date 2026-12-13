//! The home page's cover: a full-screen picture with one button, chosen in the dashboard.
//!   PUT /sites/{site}/home-cover  { image: { url, width, height, alternativeText? } | null } → { cover }
//!
//! Stored on the home page document as `cover: { image, label, to }`. The button's words
//! (`label`, default "Shop my latest print drop") and the picture's description can then be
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

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverRequest {
    image: Option<ImageInput>,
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

    match &body.image {
        Some(input) => {
            let picture = image(input, &config.api_base_url).map_err(|e| ApiError::BadRequest(e.replace("One of the images", "The picture")))?;
            // Keep the button's words if they were already reworded.
            let label = page["cover"]["label"].as_str().filter(|l| !l.trim().is_empty()).unwrap_or(DEFAULT_LABEL).to_string();
            page["cover"] = json!({ "image": picture, "label": label, "to": COVER_LINK });
        }
        None => {
            if let Some(fields) = page.as_object_mut() {
                fields.remove("cover");
            }
        }
    }
    upsert_document(&mut *tx, &tenant, DocType::Page, HOME, &page).await?;
    tx.commit().await?;
    tracing::info!(set = body.image.is_some(), "Home cover saved");
    Ok(HttpResponse::Ok().json(json!({ "cover": page.get("cover").cloned().unwrap_or(Value::Null) })))
}
