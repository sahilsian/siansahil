//! The websites' contact, commission and inquiry forms:
//!   POST /api/v1/forms/{tenantId}/submissions
//!        { formId, formTitle?, payload: { fields: [{ fieldId, fieldName, fieldType, section?, value }] }, metadata }
//!        → 201 { id }
//!
//! Messages are saved for the dashboard's Messages page; nothing is emailed.
//! Each address may send a limited number per hour.

use std::time::Duration;

use actix_web::{web, HttpRequest, HttpResponse};
use serde_json::json;
use sqlx::PgPool;

use crate::content::{tenant_exists, TenantId};
use crate::dashboard::throttle::Throttle;
use crate::form_submissions::{check, save, Submission};
use crate::routes::error::ApiError;

/// Messages one address may send per hour (all sites together).
pub struct FormThrottle(pub Throttle);

impl Default for FormThrottle {
    fn default() -> Self {
        Self(Throttle::new(20, Duration::from_secs(60 * 60)))
    }
}

#[tracing::instrument(name = "Website form sent", skip(req, body, pool, throttle), fields(tenant = %tenant_id))]
pub async fn submit(
    req: HttpRequest,
    tenant_id: web::Path<String>,
    body: web::Json<Submission>,
    pool: web::Data<PgPool>,
    throttle: web::Data<FormThrottle>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&tenant_id).map_err(ApiError::BadRequest)?;
    let client = req.connection_info().realip_remote_addr().unwrap_or("unknown").to_string();
    if throttle.0.is_blocked(&client) {
        tracing::warn!("Form refused: too many from one address");
        return Err(ApiError::TooManyRequests);
    }
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    let message = check(body.into_inner()).map_err(ApiError::BadRequest)?;
    let id = save(&pool, &tenant, &message).await?;
    throttle.0.record_failure(&client);
    tracing::info!(form = %message.form_id, files = message.attachments.len(), "Form message saved");
    Ok(HttpResponse::Created().json(json!({ "id": id })))
}
