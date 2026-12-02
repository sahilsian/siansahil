//! "How did you hear about us?", asked on the order-complete page:
//!   GET  /api/v1/survey/{tenantId}   → { question, options: ["Instagram", ...] }
//!   POST /api/v1/survey/{tenantId}   { "source": "Instagram", "sessionId": "cs_..." }  → 204
//!
//! The question and options come from the site document (`survey: { question, options }`),
//! else the defaults below. Answers are stored per site; one per checkout (a second click
//! replaces the first).

use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::content::{get_document, DocType, DocumentLookup, TenantId, SITE_KEY};
use crate::routes::error::ApiError;

pub const DEFAULT_QUESTION: &str = "How did you hear about us?";
pub const DEFAULT_OPTIONS: &[&str] =
    &["Instagram", "TikTok", "Facebook", "Google", "Friend or family", "Saw me painting", "Event or market", "Other"];

/// The site's question and options (or the defaults).
pub fn survey_of(site: &Value) -> (String, Vec<String>) {
    let question = site["survey"]["question"]
        .as_str()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .unwrap_or(DEFAULT_QUESTION)
        .to_string();
    let options: Vec<String> = site["survey"]["options"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(str::trim).filter(|o| !o.is_empty()).map(str::to_string).collect())
        .unwrap_or_default();
    let options = if options.is_empty() { DEFAULT_OPTIONS.iter().map(|o| o.to_string()).collect() } else { options };
    (question, options)
}

async fn site(pool: &PgPool, tenant: &TenantId) -> Result<Value, ApiError> {
    match get_document(pool, tenant, DocType::Site, SITE_KEY).await? {
        DocumentLookup::Found(site) => Ok(site),
        _ => Err(ApiError::TenantNotFound),
    }
}

#[tracing::instrument(name = "Get survey", skip(pool))]
pub async fn get(tenant_id: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&tenant_id).map_err(ApiError::BadRequest)?;
    let (question, options) = survey_of(&site(&pool, &tenant).await?);
    Ok(HttpResponse::Ok().json(json!({ "question": question, "options": options })))
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Answer {
    source: String,
    #[serde(default)]
    session_id: Option<String>,
}

#[tracing::instrument(name = "Answer survey", skip(pool))]
pub async fn answer(
    tenant_id: web::Path<String>,
    body: web::Json<Answer>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&tenant_id).map_err(ApiError::BadRequest)?;
    let (_, options) = survey_of(&site(&pool, &tenant).await?);
    let source = body.source.trim();
    if !options.iter().any(|o| o == source) {
        return Err(ApiError::BadRequest("Choose one of the listed answers.".into()));
    }
    let session_id = match body.session_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(id) if id.starts_with("cs_") && id.len() <= 255 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
            Some(id)
        }
        Some(_) => return Err(ApiError::BadRequest("That isn't a checkout id.".into())),
    };
    sqlx::query(
        "INSERT INTO survey_responses (id, tenant_id, source, stripe_session_id) VALUES ($1, $2, $3, $4)
         ON CONFLICT (tenant_id, stripe_session_id) WHERE stripe_session_id IS NOT NULL
         DO UPDATE SET source = EXCLUDED.source, created_at = now()",
    )
    .bind(Uuid::new_v4())
    .bind(tenant.as_ref())
    .bind(source)
    .bind(session_id)
    .execute(pool.get_ref())
    .await?;
    tracing::info!(source, "Survey answered");
    Ok(HttpResponse::NoContent().finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_can_set_its_own_question_and_options() {
        let (q, o) = survey_of(&json!({}));
        assert_eq!(q, DEFAULT_QUESTION);
        assert!(o.contains(&"Instagram".to_string()));
        let (q, o) = survey_of(&json!({ "survey": { "question": "Where did you find me?", "options": [" Instagram ", "", "Reddit"] } }));
        assert_eq!(q, "Where did you find me?");
        assert_eq!(o, ["Instagram", "Reddit"]);
    }
}
