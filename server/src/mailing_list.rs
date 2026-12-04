//! Per-tenant mailing list storage.

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::content::TenantId;
use crate::domain::SubscriberEmail;

/// Longest address accepted (RFC 5321 path limit).
const MAX_EMAIL_LEN: usize = 254;

/// A validated, normalised (trimmed + lowercased) subscriber address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriberAddress(String);

impl SubscriberAddress {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let normalised = raw.trim().to_lowercase();
        if normalised.len() > MAX_EMAIL_LEN {
            return Err("That email address is too long.".into());
        }
        SubscriberEmail::parse(normalised.clone()).map_err(|_| "Please enter a valid email address.".to_string())?;
        Ok(Self(normalised))
    }
}

impl AsRef<str> for SubscriberAddress {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Subscriber {
    pub email: String,
    pub subscribed_at: DateTime<Utc>,
}

/// Store a subscriber. Returns true when newly added, false when the
/// address was already on this tenant's list. The tenant must exist.
pub async fn add_subscriber(pool: &PgPool, tenant: &TenantId, email: &SubscriberAddress) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query(
        "INSERT INTO mailing_list_subscribers (tenant_id, email) VALUES ($1, $2)
         ON CONFLICT (tenant_id, email) DO NOTHING",
    )
    .bind(tenant.as_ref())
    .bind(email.as_ref())
    .execute(pool)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

/// Newest first.
pub async fn list_subscribers(pool: &PgPool, tenant: &TenantId) -> Result<Vec<Subscriber>, sqlx::Error> {
    sqlx::query_as(
        "SELECT email, subscribed_at FROM mailing_list_subscribers
         WHERE tenant_id = $1 ORDER BY subscribed_at DESC, email",
    )
    .bind(tenant.as_ref())
    .fetch_all(pool)
    .await
}

/// Returns false when the address wasn't subscribed.
pub async fn remove_subscriber(pool: &PgPool, tenant: &TenantId, email: &SubscriberAddress) -> Result<bool, sqlx::Error> {
    let deleted = sqlx::query("DELETE FROM mailing_list_subscribers WHERE tenant_id = $1 AND email = $2")
        .bind(tenant.as_ref())
        .bind(email.as_ref())
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected() > 0)
}

/// Who a list email goes to: each address with its unsubscribe token, oldest first.
#[derive(Debug, sqlx::FromRow)]
pub struct Recipient {
    pub email: String,
    pub unsubscribe_token: String,
}

pub async fn list_recipients(pool: &PgPool, tenant: &TenantId) -> Result<Vec<Recipient>, sqlx::Error> {
    sqlx::query_as(
        "SELECT email, unsubscribe_token FROM mailing_list_subscribers
         WHERE tenant_id = $1 ORDER BY subscribed_at, email",
    )
    .bind(tenant.as_ref())
    .fetch_all(pool)
    .await
}

/// Tokens are 32 lowercase hex characters (see the mailing_campaigns migration).
pub fn valid_token(token: &str) -> bool {
    token.len() == 32 && token.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// The unsubscribe link: true when someone was taken off the list.
pub async fn unsubscribe_by_token(pool: &PgPool, tenant: &TenantId, token: &str) -> Result<bool, sqlx::Error> {
    if !valid_token(token) {
        return Ok(false);
    }
    let deleted = sqlx::query("DELETE FROM mailing_list_subscribers WHERE tenant_id = $1 AND unsubscribe_token = $2")
        .bind(tenant.as_ref())
        .bind(token)
        .execute(pool)
        .await?;
    Ok(deleted.rows_affected() > 0)
}

/// An email sent to the list from the dashboard.
#[derive(Debug, serde::Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CampaignRecord {
    pub id: uuid::Uuid,
    pub subject: String,
    pub content: serde_json::Value,
    pub sent_by: String,
    pub recipients: i32,
    pub failed: i32,
    pub sent_at: DateTime<Utc>,
}

pub async fn record_campaign(
    pool: &PgPool,
    tenant: &TenantId,
    subject: &str,
    content: &serde_json::Value,
    sent_by: &str,
    recipients: i32,
    failed: i32,
) -> Result<uuid::Uuid, sqlx::Error> {
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO mailing_campaigns (id, tenant_id, subject, content, sent_by, recipients, failed)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(tenant.as_ref())
    .bind(subject)
    .bind(content)
    .bind(sent_by)
    .bind(recipients)
    .bind(failed)
    .execute(pool)
    .await?;
    Ok(id)
}

/// Newest first (the last 50).
pub async fn list_campaigns(pool: &PgPool, tenant: &TenantId) -> Result<Vec<CampaignRecord>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, subject, content, sent_by, recipients, failed, sent_at FROM mailing_campaigns
         WHERE tenant_id = $1 ORDER BY sent_at DESC LIMIT 50",
    )
    .bind(tenant.as_ref())
    .fetch_all(pool)
    .await
}

/// Seconds since this subject was last sent to the list, if ever (guards against double sends).
pub async fn seconds_since_sent(pool: &PgPool, tenant: &TenantId, subject: &str) -> Result<Option<f64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXTRACT(EPOCH FROM now() - max(sent_at))::float8 FROM mailing_campaigns
         WHERE tenant_id = $1 AND subject = $2",
    )
    .bind(tenant.as_ref())
    .bind(subject)
    .fetch_one(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::SubscriberAddress;

    #[test]
    fn normalises_case_and_whitespace() {
        assert_eq!(SubscriberAddress::parse("  Hello@Example.COM ").unwrap().as_ref(), "hello@example.com");
    }

    #[test]
    fn rejects_invalid_and_overlong_addresses() {
        let too_long = format!("{}@example.com", "a".repeat(250));
        for bad in ["", "   ", "not-an-email", "a@", "@b.com", too_long.as_str()] {
            assert!(SubscriberAddress::parse(bad).is_err(), "{bad:?}");
        }
    }
}
