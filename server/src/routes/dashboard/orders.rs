//! Print orders in the dashboard: the list, ticking an order off as shipped, correcting
//! its buyer and delivery details, and emailing the buyer about it ("Client communication"):
//!   GET  /sites/{site}/orders/{id}/messages → { messages: [{ id, sentTo, subject, body, sentBy, sentAt }] }
//!   POST /sites/{site}/orders/{id}/messages { subject, body } → { message }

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

/// The order's short reference, as the dashboard and the export show it: "3F9A21C7".
pub fn order_reference(id: Uuid) -> String {
    id.simple().to_string()[..8].to_uppercase()
}

/// The order's email address: None if it isn't this site's order, Some(None) if it has none.
async fn order_email(pool: &PgPool, tenant: &crate::content::TenantId, id: Uuid) -> Result<Option<Option<String>>, sqlx::Error> {
    let row: Option<(Option<String>,)> = sqlx::query_as("SELECT customer_email FROM print_orders WHERE tenant_id = $1 AND id = $2")
        .bind(tenant.as_ref())
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(email,)| email))
}

#[derive(sqlx::FromRow)]
struct MessageRow {
    id: Uuid,
    sent_to: String,
    subject: String,
    body: String,
    sent_by: String,
    sent_at: chrono::DateTime<chrono::Utc>,
}

fn message_json(m: &MessageRow) -> serde_json::Value {
    json!({ "id": m.id, "sentTo": m.sent_to, "subject": m.subject, "body": m.body, "sentBy": m.sent_by, "sentAt": m.sent_at })
}

/// GET /sites/{site}/orders/{id}/messages → what's been emailed to the buyer, oldest first.
pub async fn messages(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String)>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let (site, id) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    let id = Uuid::parse_str(&id).map_err(|_| ApiError::NotFound("order", id.clone()))?;
    if order_email(&pool, &tenant, id).await?.is_none() {
        return Err(ApiError::NotFound("order", id.to_string()));
    }
    let rows: Vec<MessageRow> = sqlx::query_as(
        "SELECT id, sent_to, subject, body, sent_by, sent_at FROM order_messages WHERE tenant_id = $1 AND order_id = $2 ORDER BY sent_at",
    )
    .bind(tenant.as_ref())
    .bind(id)
    .fetch_all(pool.get_ref())
    .await?;
    Ok(HttpResponse::Ok().json(json!({ "messages": rows.iter().map(message_json).collect::<Vec<_>>() })))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendRequest {
    subject: String,
    /// The dashboard's rich text (markdown subset, as in list emails).
    body: String,
}

/// POST /sites/{site}/orders/{id}/messages { subject, body } → { message }: email the buyer,
/// in the site's email design, replies going to the site's own address.
#[tracing::instrument(name = "Email a buyer about their order", skip(user, path, body, pool, email_client), fields(user = %user.username, site = %path.0, order = %path.1))]
pub async fn send_message(
    SignedIn(user): SignedIn,
    path: web::Path<(String, String)>,
    body: web::Json<SendRequest>,
    pool: web::Data<PgPool>,
    email_client: web::Data<crate::email_client::EmailClient>,
) -> Result<HttpResponse, ApiError> {
    use crate::mailing_campaign::{render_with, Campaign, Footer, SiteLook};
    use crate::routes::dashboard::mailing_list::{email_error, from_name, reply_to, site_document};

    let (site, id) = path.into_inner();
    let tenant = site_for(&user, &site)?;
    let id = Uuid::parse_str(&id).map_err(|_| ApiError::NotFound("order", id.clone()))?;
    let to = match order_email(&pool, &tenant, id).await? {
        None => return Err(ApiError::NotFound("order", id.to_string())),
        Some(None) => return Err(ApiError::BadRequest("This order has no email address. Add one with Edit first.".into())),
        Some(Some(email)) => email,
    };
    if body.body.trim().is_empty() {
        return Err(ApiError::BadRequest("Write a message first.".into()));
    }
    let site_doc = site_document(&pool, &tenant).await?;
    let look = SiteLook::from_site(&site_doc);
    let campaign = Campaign {
        subject: body.subject.trim().to_string(),
        preheader: String::new(),
        heading: String::new(),
        body: body.body.clone(),
        image: None,
        button: None,
    };
    campaign.validate(&look.url).map_err(ApiError::BadRequest)?;
    let reference = order_reference(id);
    let rendered = render_with(&campaign, &look, &Footer::Order(&reference));
    let email = crate::email_client::HtmlEmail {
        to: to.clone(),
        subject: campaign.subject.clone(),
        html: rendered.html,
        text: rendered.text,
        headers: Vec::new(),
    };
    email_client.send_batch(from_name(&look), reply_to(&site_doc).as_deref(), &[email]).await.map_err(email_error)?;

    let row: MessageRow = sqlx::query_as(
        "INSERT INTO order_messages (id, tenant_id, order_id, sent_to, subject, body, sent_by) VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id, sent_to, subject, body, sent_by, sent_at",
    )
    .bind(Uuid::new_v4())
    .bind(tenant.as_ref())
    .bind(id)
    .bind(&to)
    .bind(&campaign.subject)
    .bind(&campaign.body)
    .bind(&user.username)
    .fetch_one(pool.get_ref())
    .await?;
    tracing::info!("Emailed the buyer about their order");
    Ok(HttpResponse::Ok().json(json!({ "message": message_json(&row) })))
}
