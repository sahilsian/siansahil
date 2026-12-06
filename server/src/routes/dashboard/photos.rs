//! An artwork's main photo, fetched by the server and handed to the dashboard from its
//! own origin, so the Social posts page can draw it onto a canvas and save JPGs (a
//! browser won't export a canvas painted with another site's pictures).
//!
//!   GET /sites/{site}/artworks/{slug}/photo → the photo's bytes
//!
//! Only the artwork's own first photo is ever fetched, so this can't be pointed at
//! arbitrary addresses.

use std::sync::OnceLock;
use std::time::Duration;

use actix_web::http::header;
use actix_web::{web, HttpResponse};
use sqlx::PgPool;

use super::{site_for, SignedIn};
use crate::content::{get_document, DocType, DocumentLookup, SITE_KEY};
use crate::routes::error::ApiError;

/// Largest photo passed through (original scans can be big).
const MAX_PHOTO_BYTES: usize = 80 * 1024 * 1024;

pub(crate) fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .redirect(reqwest::redirect::Policy::limited(3))
            .build()
            .expect("Failed to build the HTTP client")
    })
}

/// Where a stored image address points: as is when absolute, else on the site's address.
pub(crate) fn absolute(url: &str, site_url: &str) -> Option<String> {
    let url = url.trim();
    if url.starts_with("https://") || url.starts_with("http://") {
        return Some(url.to_string());
    }
    let site = site_url.trim().trim_end_matches('/');
    (url.starts_with('/') && !url.starts_with("//") && !site.is_empty()).then(|| format!("{site}{url}"))
}

#[tracing::instrument(name = "Artwork photo for social posts", skip(user, path, pool), fields(site = %path.0, slug = %path.1))]
pub async fn photo(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String)>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let (site, slug) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    let DocumentLookup::Found(product) = get_document(&pool, &tenant, DocType::Product, &slug).await? else {
        return Err(ApiError::NotFound("artwork", slug));
    };
    let site_url = match get_document(&pool, &tenant, DocType::Site, SITE_KEY).await? {
        DocumentLookup::Found(site) => site["url"].as_str().unwrap_or_default().to_string(),
        _ => String::new(),
    };
    let stored = product["images"][0]["url"].as_str().unwrap_or_default();
    let Some(url) = absolute(stored, &site_url) else {
        return Err(ApiError::NotFound("photo", slug));
    };

    let unreachable = |e: &dyn std::fmt::Display| {
        tracing::warn!(%url, error = %e, "Couldn't fetch an artwork photo");
        ApiError::Upstream("The artwork's photo couldn't be loaded. Check it opens on the website.".into())
    };
    let response = http().get(&url).send().await.map_err(|e| unreachable(&e))?;
    if !response.status().is_success() {
        return Err(unreachable(&response.status()));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(content_type.as_str(), "image/jpeg" | "image/png" | "image/webp" | "image/gif") {
        return Err(unreachable(&format!("not a photo ({content_type})")));
    }
    if response.content_length().is_some_and(|n| n as usize > MAX_PHOTO_BYTES) {
        return Err(ApiError::Upstream("The artwork's photo is too large to use here.".into()));
    }
    let bytes = response.bytes().await.map_err(|e| unreachable(&e))?;
    if bytes.len() > MAX_PHOTO_BYTES {
        return Err(ApiError::Upstream("The artwork's photo is too large to use here.".into()));
    }
    Ok(HttpResponse::Ok()
        .insert_header((header::CONTENT_TYPE, content_type))
        .insert_header((header::CACHE_CONTROL, "private, max-age=600"))
        .body(bytes))
}

#[cfg(test)]
mod tests {
    use super::absolute;

    #[test]
    fn photo_addresses_resolve_on_the_site() {
        assert_eq!(absolute("/mp.jpg", "https://siansahil.com/").as_deref(), Some("https://siansahil.com/mp.jpg"));
        assert_eq!(absolute("https://images.x.com/a.jpg", "").as_deref(), Some("https://images.x.com/a.jpg"));
        assert_eq!(absolute("//evil.com/a.jpg", "https://siansahil.com"), None);
        assert_eq!(absolute("/mp.jpg", ""), None);
        assert_eq!(absolute("file:///etc/passwd", "https://siansahil.com"), None);
    }
}
