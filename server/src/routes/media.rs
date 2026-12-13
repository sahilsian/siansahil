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
/// Every photo copies are made of, as (tenant_id, url): artwork and print photos, and the
/// home page's cover pictures (`cover.images`, or an older single `cover.image`).
const PHOTOS_SQL: &str = "
    SELECT tenant_id, img->>'url' AS url
    FROM documents, jsonb_array_elements(COALESCE(data->'images', '[]'::jsonb)) AS img
    WHERE doc_type IN ('product', 'print') AND img->>'url' IS NOT NULL
    UNION
    SELECT tenant_id, img->>'url' AS url
    FROM documents, jsonb_array_elements(COALESCE(
        data->'cover'->'images',
        CASE WHEN jsonb_typeof(data->'cover'->'image') = 'object' THEN jsonb_build_array(data->'cover'->'image') END,
        '[]'::jsonb
    )) AS img
    WHERE doc_type = 'page' AND key = 'home' AND img->>'url' IS NOT NULL";

async fn site_photos(pool: &PgPool, tenant: &TenantId) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(String,)> = sqlx::query_as(&format!("SELECT DISTINCT url FROM ({PHOTOS_SQL}) AS photos WHERE tenant_id = $1"))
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

/// Where a site photo lives on the web: as stored, or on the site's own address.
async fn original_url(pool: &PgPool, tenant: &TenantId, src: &str) -> Result<Option<String>, sqlx::Error> {
    let site_url = match crate::content::get_document(pool, tenant, crate::content::DocType::Site, crate::content::SITE_KEY).await? {
        crate::content::DocumentLookup::Found(site) => site["url"].as_str().unwrap_or_default().to_string(),
        _ => String::new(),
    };
    Ok(crate::routes::dashboard::photos::absolute(src, &site_url))
}

/// The original photo's bytes.
async fn fetch_original(url: &str) -> Result<web::Bytes, String> {
    let response = crate::routes::dashboard::photos::http().get(url).send().await.map_err(|e| e.to_string())?;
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

/// Make the `width` copy of `src` from its original bytes and keep it. `Ok(None)` when the
/// photo is already that small (or can't be resized): use the original.
async fn make_copy(pool: &PgPool, tenant: &TenantId, src: &str, original: web::Bytes, width: u32) -> Result<Option<Vec<u8>>, ApiError> {
    // Resizing is CPU work: off the request threads.
    let made = web::block(move || crate::media_sizes::resize(&original, width)).await.map_err(ApiError::internal)?;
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
            .execute(pool)
            .await?;
            tracing::info!(width, kb = small.len() / 1024, "Made a smaller copy of a photo");
            Ok(Some(small))
        }
        Ok(None) => Ok(None),
        Err(e) => {
            tracing::warn!(%src, error = %e, "Couldn't resize a photo; the original is used");
            Ok(None)
        }
    }
}

/// GET /api/v1/media/{tenantId}/sized?src=/mount_pleasant.jpg&w=400 → a JPEG at most that
/// wide, from one of the site's artwork or print photos. Copies are made ahead of time (see
/// [`prepare_copies`]), else the first time one is asked for, and kept (`media_variants`).
/// If one can't be made (or the photo is already that small), redirects to the original, so
/// a picture never goes missing.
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
    let Some(original) = original_url(&pool, &tenant, src).await? else {
        return Err(ApiError::NotFound("photo", src.to_string()));
    };
    let to_original = || HttpResponse::Found().insert_header((header::LOCATION, original.clone())).finish();
    let bytes = match fetch_original(&original).await {
        Ok(bytes) => bytes,
        Err(e) => {
            tracing::warn!(%original, error = %e, "Couldn't fetch a photo to resize; sending the original");
            return Ok(to_original());
        }
    };
    Ok(match make_copy(&pool, &tenant, src, bytes, width).await? {
        Some(small) => jpeg_response(small),
        None => to_original(),
    })
}

/// Make every missing copy (all of `media_sizes::WIDTHS`) of every artwork and print photo
/// on every site, one photo at a time, fetching each original once. Run shortly after the
/// server starts and then regularly, so visitors find the copies ready (new uploads too).
/// Returns how many copies were made.
pub async fn prepare_copies(pool: &PgPool) -> Result<usize, sqlx::Error> {
    let photos: Vec<(String, String)> = sqlx::query_as(&format!("SELECT DISTINCT tenant_id, url FROM ({PHOTOS_SQL}) AS photos"))
    .fetch_all(pool)
    .await?;
    let have: Vec<(String, String, i32)> = sqlx::query_as("SELECT tenant_id, source, width FROM media_variants").fetch_all(pool).await?;
    let mut made = 0;
    for (tenant, src) in photos {
        let Ok(tenant) = TenantId::parse(&tenant) else { continue };
        let missing: Vec<u32> = crate::media_sizes::WIDTHS
            .iter()
            .copied()
            .filter(|w| !have.iter().any(|(t, s, hw)| t == tenant.as_ref() && *s == src && *hw == *w as i32))
            .collect();
        if missing.is_empty() {
            continue;
        }
        let Some(original) = original_url(pool, &tenant, &src).await? else { continue };
        let bytes = match fetch_original(&original).await {
            Ok(bytes) => bytes,
            Err(e) => {
                tracing::warn!(%original, error = %e, "Couldn't fetch a photo to prepare its copies");
                continue;
            }
        };
        for width in missing {
            match make_copy(pool, &tenant, &src, bytes.clone(), width).await {
                Ok(Some(_)) => made += 1,
                Ok(None) => break, // already smaller than this width: larger ones too
                Err(e) => tracing::warn!(%src, error = %e, "Couldn't keep a photo copy"),
            }
        }
    }
    Ok(made)
}
