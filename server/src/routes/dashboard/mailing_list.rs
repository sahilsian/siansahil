use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;

use super::{site_for, DashboardConfig, SignedIn};
use crate::content::{get_document, tenant_exists, DocType, DocumentLookup, TenantId, SITE_KEY};
use crate::dashboard::accounts::User;
use crate::email_client::{EmailClient, EmailError, HtmlEmail, MAX_BATCH};
use crate::mailing_campaign::{render, Campaign, SiteLook};
use crate::mailing_list::{
    add_subscriber, list_campaigns, list_recipients, list_subscribers, record_campaign, remove_subscriber,
    seconds_since_sent, SubscriberAddress,
};
use crate::routes::error::ApiError;

/// GET /sites/{site}/mailing-list → { subscribers: [{ email, subscribedAt }] }, newest first
pub async fn list(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    Ok(HttpResponse::Ok().json(json!({ "subscribers": list_subscribers(&pool, &tenant).await? })))
}

/// Most addresses accepted in one go.
const MAX_IMPORT: usize = 5_000;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddRequest {
    emails: Vec<String>,
}

/// POST /sites/{site}/mailing-list/add { emails: [...] } → { added, alreadySubscribed, invalid: [...] }
/// For bringing in an existing list. No notification emails are sent.
#[tracing::instrument(name = "Dashboard adds subscribers", skip(user, site, body, pool), fields(user = %user.username, site = %site, count = body.emails.len()))]
pub async fn add(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    body: web::Json<AddRequest>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    if body.emails.len() > MAX_IMPORT {
        return Err(ApiError::BadRequest(format!("Add at most {MAX_IMPORT} addresses at a time.")));
    }
    let mut valid = Vec::new();
    let mut invalid = Vec::new();
    for raw in body.emails.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
        match SubscriberAddress::parse(raw) {
            Ok(email) if !valid.contains(&email) => valid.push(email),
            Ok(_) => {}
            Err(_) => invalid.push(raw.chars().take(254).collect::<String>()),
        }
    }
    let mut added = 0;
    for email in &valid {
        if add_subscriber(&pool, &tenant, email).await? {
            added += 1;
        }
    }
    tracing::info!(added, invalid = invalid.len(), "Subscribers added from the dashboard");
    Ok(HttpResponse::Ok().json(json!({ "added": added, "alreadySubscribed": valid.len() - added, "invalid": invalid })))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveRequest {
    email: String,
}

/// POST /sites/{site}/mailing-list/remove { email } → 204
/// (A body rather than the address in the URL, so addresses don't end up in access logs.)
#[tracing::instrument(name = "Dashboard removes subscriber", skip(user, site, body, pool), fields(user = %user.username, site = %site))]
pub async fn remove(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    body: web::Json<RemoveRequest>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let email = SubscriberAddress::parse(&body.email).map_err(ApiError::BadRequest)?;
    if remove_subscriber(&pool, &tenant, &email).await? {
        Ok(HttpResponse::NoContent().finish())
    } else {
        Err(ApiError::NotFound("subscriber", email.as_ref().to_string()))
    }
}

// ------------------------------------------------------------------ emails to the list

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CampaignRequest {
    campaign: Campaign,
}

/// The site document, for the email's look, sender name and reply-to address.
pub(crate) async fn site_document(pool: &PgPool, tenant: &TenantId) -> Result<Value, ApiError> {
    if !tenant_exists(pool, tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    match get_document(pool, tenant, DocType::Site, SITE_KEY).await? {
        DocumentLookup::Found(site) => Ok(site),
        _ => Err(ApiError::NotFound("site", SITE_KEY.into())),
    }
}

/// Where replies go: the site's contact address, else its notification inbox.
pub(crate) fn reply_to(site: &Value) -> Option<String> {
    [&site["contact"]["email"], &site["integrations"]["email"]["recipient"]]
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|e| SubscriberAddress::parse(e).is_ok())
        .map(str::to_string)
}

/// The sender's display name: the site's name (e.g. "Sahil Sian").
pub(crate) fn from_name(look: &SiteLook) -> &str {
    if look.name.is_empty() { "Mailing list" } else { &look.name }
}

fn unsubscribe_url(config: &DashboardConfig, tenant: &TenantId, token: &str) -> String {
    format!("{}/api/v1/mailing-list/{}/unsubscribe?token={token}", config.api_base_url, tenant.as_ref())
}

fn prepare(campaign: &Campaign, site: &Value) -> Result<SiteLook, ApiError> {
    let look = SiteLook::from_site(site);
    campaign.validate(&look.url).map_err(ApiError::BadRequest)?;
    Ok(look)
}

pub(crate) fn email_error(e: EmailError) -> ApiError {
    match e {
        EmailError::Disabled => ApiError::Upstream("Sending email isn't set up on this server yet (no Resend API key).".into()),
        EmailError::Rejected(status, detail) if matches!(status.as_u16(), 401 | 403) => {
            tracing::error!(%status, %detail, "Resend refused the API key");
            ApiError::Upstream(
                "The email service rejected this server's Resend API key. Update APP_EMAIL__RESEND_API_KEY in DigitalOcean.".into(),
            )
        }
        EmailError::Rejected(status, detail) => {
            tracing::error!(%status, %detail, "Email provider refused a mailing-list email");
            // Resend explains itself in `message` (e.g. "You can only send testing emails to
            // your own email address"); it never contains the API key.
            let reason = serde_json::from_str::<serde_json::Value>(&detail)
                .ok()
                .and_then(|v| v["message"].as_str().map(|m| m.chars().take(300).collect::<String>()))
                .filter(|m| !m.trim().is_empty());
            ApiError::Upstream(match reason {
                Some(reason) => format!("The email service didn't accept the message: {reason}"),
                None => format!("The email service didn't accept the message ({status}). Please try again in a minute."),
            })
        }
        other => {
            tracing::error!(error = %other, "Email provider refused a mailing-list email");
            ApiError::Upstream("The email service couldn't be reached. Please try again in a minute.".into())
        }
    }
}

/// POST /sites/{site}/mailing-list/campaigns/preview { campaign } → { html, subject, recipients }
pub async fn preview(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    body: web::Json<CampaignRequest>,
    pool: web::Data<PgPool>,
    config: web::Data<DashboardConfig>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let site = site_document(&pool, &tenant).await?;
    let look = SiteLook::from_site(&site);
    // Shown while writing, so it renders even before everything is filled in.
    let rendered = render(&body.campaign, &look, &unsubscribe_url(&config, &tenant, "preview"));
    let recipients = list_recipients(&pool, &tenant).await?.len();
    Ok(HttpResponse::Ok().json(json!({
        "html": rendered.html,
        "subject": body.campaign.subject.trim(),
        "recipients": recipients,
        "testRecipient": test_recipient(&user, &site),
    })))
}

/// A test goes to the signed-in person's own address, else the site's inbox, never anyone else.
fn test_recipient(user: &User, site: &Value) -> Option<String> {
    user.email
        .as_deref()
        .map(str::trim)
        .filter(|e| SubscriberAddress::parse(e).is_ok())
        .map(str::to_string)
        .or_else(|| reply_to(site))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestRequest {
    campaign: Campaign,
    /// Send the test here instead of to your own address (e.g. to check another inbox).
    #[serde(default)]
    to: Option<String>,
}

/// POST /sites/{site}/mailing-list/campaigns/test { campaign, to? } → { to }
#[tracing::instrument(name = "Dashboard sends a test list email", skip(user, site, body, pool, config, email_client), fields(user = %user.username, site = %site))]
pub async fn send_test(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    body: web::Json<TestRequest>,
    pool: web::Data<PgPool>,
    config: web::Data<DashboardConfig>,
    email_client: web::Data<EmailClient>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let site = site_document(&pool, &tenant).await?;
    let look = prepare(&body.campaign, &site)?;
    let chosen = match body.to.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(to) => Some(
            SubscriberAddress::parse(to)
                .map(|_| to.to_string())
                .map_err(|_| ApiError::BadRequest("Enter a valid email address to send the test to.".into()))?,
        ),
        None => None,
    };
    let Some(to) = chosen.or_else(|| test_recipient(&user, &site)) else {
        return Err(ApiError::BadRequest("There's no email address to send the test to. Add one to your account.".into()));
    };
    let rendered = render(&body.campaign, &look, &unsubscribe_url(&config, &tenant, "preview"));
    let email = HtmlEmail {
        to: to.clone(),
        subject: format!("[Test] {}", body.campaign.subject.trim()),
        html: rendered.html,
        text: rendered.text,
        headers: Vec::new(),
    };
    email_client.send_batch(from_name(&look), reply_to(&site).as_deref(), &[email]).await.map_err(email_error)?;
    Ok(HttpResponse::Ok().json(json!({ "to": to })))
}

/// The same subject can't go out twice within this many seconds (a double click).
const RESEND_GUARD_SECONDS: f64 = 600.0;

/// POST /sites/{site}/mailing-list/campaigns/send { campaign } → { id, recipients, failed }
/// Each subscriber gets their own copy with their own unsubscribe link.
#[tracing::instrument(name = "Dashboard sends a list email", skip(user, site, body, pool, config, email_client), fields(user = %user.username, site = %site))]
pub async fn send(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    body: web::Json<CampaignRequest>,
    pool: web::Data<PgPool>,
    config: web::Data<DashboardConfig>,
    email_client: web::Data<EmailClient>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let site = site_document(&pool, &tenant).await?;
    let campaign = &body.campaign;
    let look = prepare(campaign, &site)?;
    let subject = campaign.subject.trim().to_string();

    if seconds_since_sent(&pool, &tenant, &subject).await?.is_some_and(|s| s < RESEND_GUARD_SECONDS) {
        return Err(ApiError::Conflict(
            "An email with this subject was just sent to your list. Wait a few minutes or change the subject to send it again.".into(),
        ));
    }
    let recipients = list_recipients(&pool, &tenant).await?;
    if recipients.is_empty() {
        return Err(ApiError::BadRequest("No one is on the mailing list yet.".into()));
    }

    let reply_to = reply_to(&site);
    let mut sent = 0usize;
    let mut failed = 0usize;
    for (i, chunk) in recipients.chunks(MAX_BATCH).enumerate() {
        if i > 0 {
            // Stay well under Resend's default limit of 2 requests a second.
            actix_web::rt::time::sleep(std::time::Duration::from_millis(600)).await;
        }
        let emails: Vec<HtmlEmail> = chunk
            .iter()
            .map(|r| {
                let unsubscribe = unsubscribe_url(&config, &tenant, &r.unsubscribe_token);
                let rendered = render(campaign, &look, &unsubscribe);
                HtmlEmail {
                    to: r.email.clone(),
                    subject: subject.clone(),
                    html: rendered.html,
                    text: rendered.text,
                    // One-click unsubscribe from the inbox (RFC 8058; Gmail and Yahoo expect it).
                    headers: vec![
                        ("List-Unsubscribe".into(), format!("<{unsubscribe}>")),
                        ("List-Unsubscribe-Post".into(), "List-Unsubscribe=One-Click".into()),
                    ],
                }
            })
            .collect();
        match email_client.send_batch(from_name(&look), reply_to.as_deref(), &emails).await {
            Ok(()) => sent += chunk.len(),
            // Nothing can go out at all: say so rather than recording a send.
            Err(e @ EmailError::Disabled) => return Err(email_error(e)),
            Err(e) if sent == 0 && i == 0 => return Err(email_error(e)),
            Err(e) => {
                tracing::error!(error = %e, batch = i, "A batch of the list email failed");
                failed += chunk.len();
            }
        }
    }

    let content = serde_json::to_value(campaign).unwrap_or(Value::Null);
    let id = record_campaign(&pool, &tenant, &subject, &content, &user.username, sent as i32, failed as i32).await?;
    tracing::info!(sent, failed, "List email sent");
    Ok(HttpResponse::Ok().json(json!({ "id": id, "recipients": sent, "failed": failed })))
}

/// GET /sites/{site}/mailing-list/campaigns → { campaigns: [...] }, newest first
pub async fn campaigns(
    SignedIn(user): SignedIn,
    site: web::Path<String>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    Ok(HttpResponse::Ok().json(json!({ "campaigns": list_campaigns(&pool, &tenant).await? })))
}
