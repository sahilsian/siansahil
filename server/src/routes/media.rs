//! Public image delivery for uploads made in the dashboard:
//!   GET /api/v1/media/{tenantId}/{sha256}.{jpg|png|webp}
//!   GET /api/v1/media/{tenantId}/sized?src=…&w=400   a smaller copy of an artwork or print photo
//!
//! The address contains a hash of the content, so a URL always means the same
//! bytes and can be cached forever.

use actix_web::http::header;
use actix_web::{web, HttpResponse};
use sqlx::PgPool;

use crate::content::TenantId;
use crate::dashboard::media::{self, ImageKind};
use crate::routes::error::ApiError;

pub async fn get(path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let (tenant, file) = path.into_inner();
    let tenant = TenantId::parse(&tenant).map_err(ApiError::BadRequest)?;
    let not_found = || ApiError::NotFound("image", file.clone());

    let (id, ext) = file.split_once('.').ok_or_else(not_found)?;
    let valid_id = id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let kind = ImageKind::from_extension(ext).filter(|_| valid_id).ok_or_else(not_found)?;

    let (content_type, bytes) = media::fetch(&pool, &tenant, id).await?.ok_or_else(not_found)?;
    if content_type != kind.content_type() {
        return Err(not_found());
    }
    Ok(HttpResponse::Ok()
        .insert_header((header::CONTENT_TYPE, content_type))
        .insert_header((header::CACHE_CONTROL, "public, max-age=31536000, immutable"))
        .insert_header((header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .insert_header((header::CONTENT_SECURITY_POLICY, "default-src 'none'"))
        .body(bytes))
}

/// Most bytes fetched for one original photo.
const MAX_ORIGINAL_BYTES: usize = 120 * 1024 * 1024;

#[derive(serde::Deserialize)]
pub struct SizedQuery {
    /// The photo's address as stored on an artwork or print, e.g. "/mount_pleasant.jpg".
    src: String,
    /// Wanted width; rounded up to one of `media_sizes::WIDTHS`.
    #[serde(default)]
    w: Option<u32>,
}

/// Every photo address on the site's artworks and prints (the only photos resized).
async fn site_photos(pool: &PgPool, tenant: &TenantId) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT img->>'url' FROM documents, jsonb_array_elements(COALESCE(data->'images', '[]'::jsonb)) AS img
         WHERE tenant_id = $1 AND doc_type IN ('product', 'print') AND img->>'url' IS NOT NULL",
    )
    .bind(tenant.as_ref())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(url,)| url).collect())
}

fn jpeg_response(bytes: Vec<u8>) -> HttpResponse {
    HttpResponse::Ok()
        .insert_header((header::CONTENT_TYPE, "image/jpeg"))
        // A day fresh, then refreshed in the background (the original may be replaced).
        .insert_header((header::CACHE_CONTROL, "public, max-age=86400, stale-while-revalidate=604800"))
        .insert_header((header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .insert_header((header::CONTENT_SECURITY_POLICY, "default-src 'none'"))
        .body(bytes)
}

/// GET /api/v1/media/{tenantId}/sized?src=/mount_pleasant.jpg&w=400 → a JPEG at most that
/// wide, made from one of the site's artwork or print photos the first time it's asked for
/// and kept (`media_variants`). If it can't be made (or the photo is already that small),
/// redirects to the original, so a picture never goes missing.
#[tracing::instrument(name = "Sized photo", skip(pool, query), fields(tenant = %tenant_id, w = ?query.w))]
pub async fn sized(tenant_id: web::Path<String>, query: web::Query<SizedQuery>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&tenant_id).map_err(ApiError::BadRequest)?;
    let src = query.src.trim();
    let width = crate::media_sizes::snap_width(query.w.unwrap_or(1000));

    let kept: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT bytes FROM media_variants WHERE tenant_id = $1 AND source = $2 AND width = $3")
            .bind(tenant.as_ref())
            .bind(src)
            .bind(width as i32)
            .fetch_optional(pool.get_ref())
            .await?;
    if let Some((bytes,)) = kept {
        return Ok(jpeg_response(bytes));
    }

    if !site_photos(&pool, &tenant).await?.iter().any(|u| u == src) {
        return Err(ApiError::NotFound("photo", src.to_string()));
    }
    let site_url = match crate::content::get_document(&pool, &tenant, crate::content::DocType::Site, crate::content::SITE_KEY).await? {
        crate::content::DocumentLookup::Found(site) => site["url"].as_str().unwrap_or_default().to_string(),
        _ => String::new(),
    };
    let Some(original) = crate::routes::dashboard::photos::absolute(src, &site_url) else {
        return Err(ApiError::NotFound("photo", src.to_string()));
    };
    let to_original = || HttpResponse::Found().insert_header((header::LOCATION, original.clone())).finish();

    let fetched = async {
        let response = crate::routes::dashboard::photos::http().get(&original).send().await.map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("status {}", response.status()));
        }
        if response.content_length().is_some_and(|n| n as usize > MAX_ORIGINAL_BYTES) {
            return Err("too large".to_string());
        }
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        if bytes.len() > MAX_ORIGINAL_BYTES {
            return Err("too large".to_string());
        }
        Ok(bytes)
    }
    .await;
    let bytes = match fetched {
        Ok(bytes) => bytes,
        Err(e) => {
            tracing::warn!(%original, error = %e, "Couldn't fetch a photo to resize; sending the original");
            return Ok(to_original());
        }
    };

    // Resizing is CPU work: off the request threads.
    let made = web::block(move || crate::media_sizes::resize(&bytes, width)).await.map_err(ApiError::internal)?;
    match made {
        Ok(Some(small)) => {
            sqlx::query(
                "INSERT INTO media_variants (tenant_id, source, width, bytes) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (tenant_id, source, width) DO UPDATE SET bytes = EXCLUDED.bytes, created_at = now()",
            )
            .bind(tenant.as_ref())
            .bind(src)
            .bind(width as i32)
            .bind(&small)
            .execute(pool.get_ref())
            .await?;
            tracing::info!(width, kb = small.len() / 1024, "Made a smaller copy of a photo");
            Ok(jpeg_response(small))
        }
        Ok(None) => Ok(to_original()),
        Err(e) => {
            tracing::warn!(%original, error = %e, "Couldn't resize a photo; sending the original");
            Ok(to_original())
        }
    }
}
