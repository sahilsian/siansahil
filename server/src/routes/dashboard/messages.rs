//! Messages from the websites' forms, in the dashboard: list, mark read, delete, and
//! download the files sent with them.

use actix_web::http::header;
use actix_web::{web, HttpResponse};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{site_for, SignedIn};
use crate::form_submissions;
use crate::routes::error::ApiError;

fn message_id(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::NotFound("message", raw.to_string()))
}

/// GET /sites/{site}/messages → { messages: [...] }
pub async fn list(SignedIn(user): SignedIn, site: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let messages = form_submissions::list(&pool, &tenant).await?;
    Ok(HttpResponse::Ok().json(json!({ "messages": messages })))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadRequest {
    read: bool,
}

/// PUT /sites/{site}/messages/{id} { read } → 204
pub async fn update(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String)>,
    body: web::Json<ReadRequest>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let (site, id) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    if !form_submissions::set_read(&pool, &tenant, message_id(&id)?, body.read).await? {
        return Err(ApiError::NotFound("message", id));
    }
    Ok(HttpResponse::NoContent().finish())
}

/// DELETE /sites/{site}/messages/{id} → 204
#[tracing::instrument(name = "Delete form message", skip(user, path, pool), fields(user = %user.username, site = %path.0, message = %path.1))]
pub async fn delete(SignedIn(user): SignedIn, path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let (site, id) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    if !form_submissions::delete(&pool, &tenant, message_id(&id)?).await? {
        return Err(ApiError::NotFound("message", id));
    }
    Ok(HttpResponse::NoContent().finish())
}

/// GET /sites/{site}/messages/{id}/files/{fileId} → the file. Photos open in the
/// browser; anything else downloads.
pub async fn file(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String, String)>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let (site, id, file) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    let file_id = Uuid::parse_str(&file).map_err(|_| ApiError::NotFound("file", file.clone()))?;
    let Some((filename, content_type, bytes)) = form_submissions::attachment(&pool, &tenant, message_id(&id)?, file_id).await? else {
        return Err(ApiError::NotFound("file", file));
    };
    // Only plain photo types are shown inline (never SVG or HTML, which could run scripts).
    let inline = matches!(content_type.as_str(), "image/jpeg" | "image/png" | "image/gif" | "image/webp");
    let disposition = format!(
        "{}; filename=\"{}\"",
        if inline { "inline" } else { "attachment" },
        filename.replace(['"', '\\'], "_").chars().filter(char::is_ascii).collect::<String>()
    );
    Ok(HttpResponse::Ok()
        .insert_header((header::CONTENT_TYPE, if inline { content_type.as_str() } else { "application/octet-stream" }))
        .insert_header((header::CONTENT_DISPOSITION, disposition))
        .insert_header((header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'"))
        .body(bytes))
}
