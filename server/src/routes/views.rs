//! Page views for paintings and prints, counted per day (no cookies, nothing personal):
//!   POST /api/v1/views/{tenantId}   body (text/plain JSON) { "kind": "print" | "artwork", "slug": "..." } → 204
//! The websites call it once per visit to a page (their own browser session check), and the
//! dashboard reads the totals:
//!   GET  /api/v1/dashboard/sites/{site}/views → { artworks: { slug: Counts }, prints: { slug: Counts } }
//!   where Counts = { last7, last30, total }.
//!
//! Search engines and other bots are skipped, and one address can't count more than a few
//! hundred views an hour (kept in memory only), so the numbers stay honest.

use std::collections::HashMap;
use std::time::Duration;

use actix_web::{web, HttpRequest, HttpResponse};
use serde_json::{json, Map, Value};
use sqlx::PgPool;

use crate::content::{get_document, DocType, DocumentKey, DocumentLookup, TenantId};
use crate::dashboard::throttle::Throttle;
use crate::routes::dashboard::{site_for, SignedIn};
use crate::routes::error::ApiError;

/// Most views one address can add per hour.
const VIEWS_PER_HOUR: u32 = 300;

pub struct ViewThrottle(Throttle);

impl Default for ViewThrottle {
    fn default() -> Self {
        Self(Throttle::new(VIEWS_PER_HOUR, Duration::from_secs(60 * 60)))
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewRequest {
    kind: String,
    slug: String,
}

/// Crawlers, link previews and monitoring tools, by their user agent.
fn is_bot(req: &HttpRequest) -> bool {
    let agent = req.headers().get("user-agent").and_then(|v| v.to_str().ok()).unwrap_or_default().to_lowercase();
    agent.is_empty()
        || ["bot", "crawl", "spider", "slurp", "preview", "facebookexternalhit", "headless", "lighthouse", "curl", "wget", "python", "monitor"]
            .iter()
            .any(|word| agent.contains(word))
}

pub async fn record(
    tenant_id: web::Path<String>,
    req: HttpRequest,
    body: web::Bytes,
    pool: web::Data<PgPool>,
    throttle: web::Data<ViewThrottle>,
) -> Result<HttpResponse, ApiError> {
    let done = || HttpResponse::NoContent().finish();
    let tenant = TenantId::parse(&tenant_id).map_err(ApiError::BadRequest)?;
    let request: ViewRequest = serde_json::from_slice(&body).map_err(|_| ApiError::BadRequest("Invalid view.".into()))?;
    let doc_type = match request.kind.as_str() {
        "artwork" => DocType::Product,
        "print" => DocType::Print,
        _ => return Err(ApiError::BadRequest("Unknown kind of page.".into())),
    };
    let slug = DocumentKey::parse(&request.slug).map_err(ApiError::BadRequest)?;
    if is_bot(&req) {
        return Ok(done());
    }
    let client = crate::routes::dashboard::client_key(&req);
    if throttle.0.is_blocked(&client) {
        return Ok(done());
    }
    throttle.0.record_failure(&client);
    // Only pages that exist (so made-up names can't fill the table).
    match get_document(&pool, &tenant, doc_type, slug.as_ref()).await? {
        DocumentLookup::Found(_) => {}
        _ => return Ok(done()),
    }
    sqlx::query(
        "INSERT INTO page_views (tenant_id, kind, slug, day, views) VALUES ($1, $2, $3, (now() AT TIME ZONE 'America/Vancouver')::date, 1)
         ON CONFLICT (tenant_id, kind, slug, day) DO UPDATE SET views = page_views.views + 1",
    )
    .bind(tenant.as_ref())
    .bind(&request.kind)
    .bind(slug.as_ref())
    .execute(pool.get_ref())
    .await?;
    Ok(done())
}

/// GET /sites/{site}/views → { artworks: { slug: { last7, last30, total } }, prints: { … } }
pub async fn totals(SignedIn(user): SignedIn, site: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = site_for(&user, &site)?;
    let rows: Vec<(String, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT kind, slug,
                COALESCE(SUM(views) FILTER (WHERE day > (now() AT TIME ZONE 'America/Vancouver')::date - 7), 0)::BIGINT,
                COALESCE(SUM(views) FILTER (WHERE day > (now() AT TIME ZONE 'America/Vancouver')::date - 30), 0)::BIGINT,
                SUM(views)::BIGINT
         FROM page_views WHERE tenant_id = $1 GROUP BY kind, slug",
    )
    .bind(tenant.as_ref())
    .fetch_all(pool.get_ref())
    .await?;
    let mut by_kind: HashMap<&str, Map<String, Value>> = HashMap::from([("artwork", Map::new()), ("print", Map::new())]);
    for (kind, slug, last7, last30, total) in rows {
        if let Some(map) = by_kind.get_mut(kind.as_str()) {
            map.insert(slug, json!({ "last7": last7, "last30": last30, "total": total }));
        }
    }
    Ok(HttpResponse::Ok().json(json!({
        "artworks": by_kind.remove("artwork").unwrap_or_default(),
        "prints": by_kind.remove("print").unwrap_or_default(),
    })))
}
