//! Public mailing-list signup:
//!   POST /api/v1/mailing-list/{tenantId}/subscribers   { "email": "..." }
//!
//! Stores the address, then (only for a new address) emails the tenant a
//! notification via Resend, using `integrations.email` from its site document.

use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::content::{get_document, tenant_exists, DocType, DocumentLookup, TenantId, SITE_KEY};
use crate::email_client::{Email, EmailClient, EmailError};
use crate::mailing_list::{add_subscriber, SubscriberAddress};
use crate::routes::error::ApiError;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscribeRequest {
    email: String,
}

#[tracing::instrument(name = "Mailing list signup", skip(body, pool, email_client))]
pub async fn subscribe(
    tenant_id: web::Path<String>,
    body: web::Json<SubscribeRequest>,
    pool: web::Data<PgPool>,
    email_client: web::Data<EmailClient>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&tenant_id).map_err(ApiError::BadRequest)?;
    let email = SubscriberAddress::parse(&body.email).map_err(ApiError::BadRequest)?;
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }

    let is_new = add_subscriber(&pool, &tenant, &email).await?;
    if is_new {
        // Stored successfully: tell the tenant. A failed notification must not
        // fail the signup, so it's logged rather than returned.
        if let Err(e) = notify_tenant(&pool, &email_client, &tenant, &email).await {
            tracing::error!(error = %e, "Stored subscriber but failed to send the notification email");
        }
    }

    // Same response for new and existing addresses, so the endpoint can't be
    // used to discover who is on a list.
    Ok(HttpResponse::Ok().json(json!({ "status": "subscribed" })))
}

async fn notify_tenant(
    pool: &PgPool,
    email_client: &EmailClient,
    tenant: &TenantId,
    subscriber: &SubscriberAddress,
) -> Result<(), String> {
    let site = match get_document(pool, tenant, DocType::Site, SITE_KEY).await.map_err(|e| e.to_string())? {
        DocumentLookup::Found(site) => site,
        _ => return Err("tenant has no site document".into()),
    };
    let settings = &site["integrations"]["email"];
    let recipient = settings["recipient"].as_str().filter(|r| !r.trim().is_empty());
    let Some(recipient) = recipient else {
        return Err("site document has no integrations.email.recipient".into());
    };
    let from_name = settings["fromName"].as_str().unwrap_or("Website");
    let site_name = site_name(&site);

    let subject = format!("New mailing list subscriber: {}", subscriber.as_ref());
    let text = format!(
        "{} just joined the {} mailing list.\n\nSubscribed: {}",
        subscriber.as_ref(),
        site_name,
        chrono::Utc::now().format("%Y-%m-%d %H:%M UTC"),
    );

    email_client
        .send(&Email { from_name, to: recipient, subject: &subject, text: &text, reply_to: Some(subscriber.as_ref()) })
        .await
        .or_else(|e| match e {
            // Not an error worth alarming on locally: there's simply no key.
            EmailError::Disabled => {
                tracing::info!("Email disabled; skipped mailing list notification");
                Ok(())
            }
            other => Err(other.to_string()),
        })
}

fn site_name(site: &Value) -> &str {
    site["name"].as_str().unwrap_or("your site's")
}

// ------------------------------------------------------------------ unsubscribe

#[derive(serde::Deserialize)]
pub struct UnsubscribeQuery {
    #[serde(default)]
    token: String,
}

/// GET /api/v1/mailing-list/{tenantId}/unsubscribe?token=… → a page with an Unsubscribe button.
/// (A button rather than unsubscribing on GET, so link scanners in inboxes can't do it.)
pub async fn unsubscribe_page(
    tenant_id: web::Path<String>,
    query: web::Query<UnsubscribeQuery>,
    pool: web::Data<PgPool>,
) -> HttpResponse {
    let name = page_site_name(&pool, &tenant_id).await;
    let token = query.token.trim();
    if !crate::mailing_list::valid_token(token) {
        return page(&name, "This unsubscribe link isn't valid.", "If you keep getting emails you don't want, reply to one and ask to be removed.", None);
    }
    let action = format!("?token={token}");
    page(&name, "Unsubscribe?", &format!("You'll stop getting emails from the {name} mailing list."), Some(&action))
}

/// POST /api/v1/mailing-list/{tenantId}/unsubscribe?token=…
/// The page's button, and one-click unsubscribe from the inbox (RFC 8058).
#[tracing::instrument(name = "Mailing list unsubscribe", skip(query, pool))]
pub async fn unsubscribe(
    tenant_id: web::Path<String>,
    query: web::Query<UnsubscribeQuery>,
    pool: web::Data<PgPool>,
) -> HttpResponse {
    let name = page_site_name(&pool, &tenant_id).await;
    let Ok(tenant) = TenantId::parse(&tenant_id) else {
        return page(&name, "This unsubscribe link isn't valid.", "", None);
    };
    match crate::mailing_list::unsubscribe_by_token(&pool, &tenant, query.token.trim()).await {
        Ok(removed) => {
            tracing::info!(removed, "Unsubscribe link used");
            // Same answer either way: already-removed people just see they're off the list.
            page(&name, "You're unsubscribed.", &format!("You won't get any more emails from the {name} mailing list."), None)
        }
        Err(e) => {
            tracing::error!(error = %e, "Failed to unsubscribe");
            page(&name, "Something went wrong.", "Please try the link again in a minute.", None)
        }
    }
}

async fn page_site_name(pool: &PgPool, tenant_id: &str) -> String {
    let Ok(tenant) = TenantId::parse(tenant_id) else { return "this".into() };
    match get_document(pool, &tenant, DocType::Site, SITE_KEY).await {
        Ok(DocumentLookup::Found(site)) => site["name"].as_str().unwrap_or("this").to_string(),
        _ => "this".into(),
    }
}

fn page(site_name: &str, title: &str, message: &str, confirm_action: Option<&str>) -> HttpResponse {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let button = confirm_action
        .map(|action| {
            format!(
                r#"<form method="post" action="{}"><button type="submit">Unsubscribe</button></form>"#,
                esc(action)
            )
        })
        .unwrap_or_default();
    let html = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><title>{title} · {site}</title>
<style>
body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#EDEDED;font-family:Georgia,'Times New Roman',serif;color:#1a1a1a}}
main{{max-width:28rem;margin:1.5rem;padding:2.5rem 2rem;background:#fff;text-align:center}}
h1{{font-weight:normal;font-size:1.8rem;margin:0 0 .75rem}} p{{line-height:1.6;color:#555;margin:0 0 1.5rem}}
button{{font:inherit;font-size:1rem;padding:.8rem 2rem;border:0;border-radius:6px;background:#191515;color:#fff;cursor:pointer}}
</style></head>
<body><main><h1>{title}</h1><p>{message}</p>{button}</main></body></html>"#,
        title = esc(title),
        site = esc(site_name),
        message = esc(message),
    );
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .insert_header(("Cache-Control", "no-store"))
        .insert_header(("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'"))
        .body(html)
}
