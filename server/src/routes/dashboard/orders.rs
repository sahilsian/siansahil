//! Print orders in the dashboard: the list, ticking an order off as shipped, and
//! correcting its buyer and delivery details.

use actix_web::{web, HttpResponse};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use super::{site_for, SignedIn};
use crate::content::tenant_exists;
use crate::dashboard::orders::{list_orders, set_shipped, update_details, OrderDetails};
use crate::dashboard::stripe::Stripe;
use crate::routes::error::ApiError;

/// GET /sites/{site}/orders → { orders: [...], connected }
/// `connected`: this site's Stripe webhook is set up, so new sales are recorded.
pub async fn list(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    let orders = list_orders(&pool, &tenant).await?;
    Ok(HttpResponse::Ok().json(json!({ "orders": orders, "connected": stripe.webhook_secret(&tenant).is_some() })))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderUpdate {
    shipped: Option<bool>,
    details: Option<OrderDetails>,
}

/// PUT /sites/{site}/orders/{id} { shipped?, details? } → 204
#[tracing::instrument(name = "Update order", skip(user, path, body, pool), fields(user = %user.username, site = %path.0, order = %path.1))]
pub async fn update(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String)>,
    body: web::Json<OrderUpdate>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let (site, id) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    let id = Uuid::parse_str(&id).map_err(|_| ApiError::NotFound("order", id.clone()))?;
    let missing = || ApiError::NotFound("order", id.to_string());
    if let Some(details) = &body.details {
        if !update_details(&pool, &tenant, id, details).await?.map_err(ApiError::BadRequest)? {
            return Err(missing());
        }
    }
    if let Some(shipped) = body.shipped {
        if !set_shipped(&pool, &tenant, id, shipped).await? {
            return Err(missing());
        }
    }
    Ok(HttpResponse::NoContent().finish())
}
