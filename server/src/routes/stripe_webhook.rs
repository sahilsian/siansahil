//! Stripe → this server, one endpoint per site (each site has its own Stripe account):
//!   POST /api/v1/stripe/{tenantId}/webhook
//!
//! Set up in each site's Stripe dashboard (Developers → Webhooks) with the event
//! `checkout.session.completed`, `checkout.session.async_payment_succeeded` and
//! `checkout.session.expired` (which frees the copies an unpaid checkout was holding),
//! then put the endpoint's signing secret in `APP_STRIPE__WEBHOOK_SECRETS__<SITEID>`.
//!
//! For each paid checkout: records the order once, marks a limited edition sold out
//! when its last copy sells (or an original painting sold), and emails the site owner the
//! buyer and shipping address.

use actix_web::{web, HttpRequest, HttpResponse};
use secrecy::ExposeSecret;
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::content::{get_document, DocType, DocumentLookup, TenantId, SITE_KEY};
use crate::dashboard::orders::{address_lines, copies_sold, is_sold_out, record_order, release_hold, NewOrder};
use crate::dashboard::prints::{display_name, shipping_label, PrintStripe};
use crate::dashboard::stripe::{verify_webhook_signature, Stripe};
use crate::email_client::{Email, EmailClient, EmailError};
use crate::routes::dashboard::DashboardConfig;
use crate::routes::error::ApiError;

/// How old a delivery may be (Stripe's own libraries use 5 minutes).
const TOLERANCE_SECS: i64 = 300;

#[tracing::instrument(name = "Stripe webhook", skip(request, body, pool, stripe, email_client, config))]
pub async fn receive(
    tenant_id: web::Path<String>,
    request: HttpRequest,
    body: web::Bytes,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
    email_client: web::Data<EmailClient>,
    config: web::Data<DashboardConfig>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&tenant_id).map_err(ApiError::BadRequest)?;
    let Some(secret) = stripe.webhook_secret(&tenant) else {
        tracing::warn!("Webhook for a site with no webhook secret configured");
        return Err(ApiError::BadRequest("This site isn't set up to receive Stripe webhooks.".into()));
    };
    let signature = request.headers().get("Stripe-Signature").and_then(|v| v.to_str().ok()).unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    if !verify_webhook_signature(&body, signature, secret.expose_secret().trim(), now, TOLERANCE_SECS) {
        tracing::warn!("Rejected a Stripe webhook with a bad signature");
        return Err(ApiError::BadRequest("Invalid signature.".into()));
    }
    let event: Value = serde_json::from_slice(&body).map_err(|_| ApiError::BadRequest("Invalid JSON.".into()))?;

    let kind = event["type"].as_str().unwrap_or_default();
    let session = &event["data"]["object"];
    // Sites can share one Stripe account, so every site's endpoint hears every sale: only
    // handle this site's own (their checkouts and payment links name the site).
    if let Some(site) = session["metadata"]["tenant"].as_str() {
        if site != tenant.as_ref() {
            tracing::info!(other = site, "Ignored another site's checkout");
            return Ok(HttpResponse::Ok().json(json!({ "received": true })));
        }
    }
    let paid = session["payment_status"].as_str() == Some("paid");
    match kind {
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" if paid => {
            handle_paid_checkout(&pool, &email_client, &config, &tenant, session).await?;
        }
        // Closed unpaid: its copies are free again.
        "checkout.session.expired" => {
            if let Some(hold) = session["metadata"]["reservation"].as_str() {
                release_hold(pool.get_ref(), &tenant, hold).await?;
                tracing::info!("Unpaid checkout expired; its copies are released");
            }
        }
        // Anything else (incl. unpaid/pending checkouts) is acknowledged and ignored.
        _ => tracing::info!(kind, "Ignored Stripe event"),
    }
    Ok(HttpResponse::Ok().json(json!({ "received": true })))
}

async fn handle_paid_checkout(
    pool: &PgPool,
    email_client: &EmailClient,
    config: &DashboardConfig,
    tenant: &TenantId,
    session: &Value,
) -> Result<(), ApiError> {
    if let Some(slug) = session["metadata"]["original"].as_str() {
        return handle_paid_original(pool, email_client, config, tenant, session, slug).await;
    }
    if let Some(slug) = session["metadata"]["supply"].as_str() {
        return handle_paid_supply(pool, email_client, config, tenant, session, slug).await;
    }
    let mut tx = pool.begin().await?;
    // Which print: the payment link it was bought through, else the link's metadata.
    let link = session["payment_link"].as_str().unwrap_or_default();
    let mut print: Option<(String, Value)> = if link.is_empty() {
        None
    } else {
        sqlx::query_as(
            "SELECT key, data FROM documents WHERE tenant_id = $1 AND doc_type = 'print'
             AND data->'stripe'->>'paymentLinkId' = $2 FOR UPDATE",
        )
        .bind(tenant.as_ref())
        .bind(link)
        .fetch_optional(&mut *tx)
        .await?
    };
    if print.is_none() {
        if let Some(slug) = session["metadata"]["print"].as_str() {
            print = sqlx::query_as(
                "SELECT key, data FROM documents WHERE tenant_id = $1 AND doc_type = 'print' AND key = $2 FOR UPDATE",
            )
            .bind(tenant.as_ref())
            .bind(slug)
            .fetch_optional(&mut *tx)
            .await?;
        }
    }

    let name = match &print {
        Some((_, doc)) => {
            let painting: Option<(Value,)> =
                sqlx::query_as("SELECT data FROM documents WHERE tenant_id = $1 AND doc_type = 'product' AND key = $2")
                    .bind(tenant.as_ref())
                    .bind(doc["painting"].as_str().unwrap_or_default())
                    .fetch_optional(&mut *tx)
                    .await?;
            let painting_title = painting.as_ref().and_then(|(p,)| p["title"].as_str()).unwrap_or_default();
            display_name(doc, painting_title)
        }
        None => "Print (couldn't match it to a print on the site)".to_string(),
    };
    let Some(mut order) = NewOrder::from_session(session, print.as_ref().map(|(k, _)| k.clone()), name) else {
        return Err(ApiError::BadRequest("Checkout session without an id.".into()));
    };
    // Which shipping option they chose, by name (so pickup vs delivery is clear).
    if let Some(rate_id) = order.shipping_rate_id.clone() {
        let site: Option<(Value,)> = sqlx::query_as("SELECT data FROM documents WHERE tenant_id = $1 AND doc_type = 'site' AND key = $2")
            .bind(tenant.as_ref())
            .bind(SITE_KEY)
            .fetch_optional(&mut *tx)
            .await?;
        order.shipping_method = site.and_then(|(site,)| shipping_label(&site, &rate_id));
    }
    let Some(order_id) = record_order(&mut *tx, tenant, &order).await? else {
        tracing::info!(session = %order.stripe_session_id, "Checkout already recorded");
        return Ok(());
    };

    // The order now counts these copies, so the checkout's hold ends.
    if let Some(hold) = session["metadata"]["reservation"].as_str() {
        release_hold(&mut *tx, tenant, hold).await?;
    }

    // The last copy of a limited edition: sold out from now on.
    if let Some((slug, mut doc)) = print {
        let sold = copies_sold(&mut *tx, tenant, &slug).await?;
        if is_sold_out(doc["editionSize"].as_u64(), sold) {
            doc["soldOut"] = json!(true);
            // Stripe closes a payment link at its purchase limit on its own; record that too.
            let mut state = PrintStripe::from_print(&doc);
            state.active = false;
            doc["stripe"] = serde_json::to_value(&state).expect("stripe state serializes");
            crate::content::upsert_document(&mut *tx, tenant, DocType::Print, &slug, &doc).await?;
            tracing::info!(print = %slug, sold, "Edition sold out");
        }
    }
    tx.commit().await?;
    tracing::info!(order = %order_id, "Print order recorded");

    if let Err(e) = notify_owner(pool, email_client, config, tenant, &order).await {
        tracing::error!(error = %e, "Recorded an order but failed to send the notification email");
    }
    Ok(())
}

/// An original painting paid for: record the order (under `original:{slug}`), end its hold,
/// and mark the painting sold: off sale, shown as Sold on the website.
async fn handle_paid_original(
    pool: &PgPool,
    email_client: &EmailClient,
    config: &DashboardConfig,
    tenant: &TenantId,
    session: &Value,
    slug: &str,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let product: Option<(Value,)> =
        sqlx::query_as("SELECT data FROM documents WHERE tenant_id = $1 AND doc_type = 'product' AND key = $2 FOR UPDATE")
            .bind(tenant.as_ref())
            .bind(slug)
            .fetch_optional(&mut *tx)
            .await?;
    let name = match &product {
        Some((doc,)) => crate::routes::checkout::original_name(doc),
        None => format!("Original painting ({slug}, no longer on the site)"),
    };
    let key = crate::routes::checkout::original_key(slug);
    let Some(mut order) = NewOrder::from_session(session, Some(key), name) else {
        return Err(ApiError::BadRequest("Checkout session without an id.".into()));
    };
    if let Some(rate_id) = order.shipping_rate_id.clone() {
        let site: Option<(Value,)> = sqlx::query_as("SELECT data FROM documents WHERE tenant_id = $1 AND doc_type = 'site' AND key = $2")
            .bind(tenant.as_ref())
            .bind(SITE_KEY)
            .fetch_optional(&mut *tx)
            .await?;
        order.shipping_method = site.and_then(|(site,)| shipping_label(&site, &rate_id));
    }
    let Some(order_id) = record_order(&mut *tx, tenant, &order).await? else {
        tracing::info!(session = %order.stripe_session_id, "Checkout already recorded");
        return Ok(());
    };
    if let Some(hold) = session["metadata"]["reservation"].as_str() {
        release_hold(&mut *tx, tenant, hold).await?;
    }
    if let Some((mut doc,)) = product {
        // Sold: no longer offered (its Stripe product is archived the next time the artwork's
        // store is saved; checkout already refuses it), and shown as Sold.
        let mut store = crate::dashboard::store::ProductStore::from_product(&doc);
        store.original_available = false;
        if let Some(item) = store.original.as_mut() {
            item.active = false;
        }
        doc["store"] = serde_json::to_value(&store).expect("store serializes");
        doc["availability"] = json!({ "status": "sold" });
        crate::content::upsert_document(&mut *tx, tenant, DocType::Product, slug, &doc).await?;
    }
    tx.commit().await?;
    tracing::info!(order = %order_id, original = %slug, "Original painting sold");

    if let Err(e) = notify_owner(pool, email_client, config, tenant, &order).await {
        tracing::error!(error = %e, "Recorded an order but failed to send the notification email");
    }
    Ok(())
}

/// Supplies paid for (e.g. 120 spindles): record the order (under `supply:{slug}`), to be
/// picked up at the supply's address.
async fn handle_paid_supply(
    pool: &PgPool,
    email_client: &EmailClient,
    config: &DashboardConfig,
    tenant: &TenantId,
    session: &Value,
    slug: &str,
) -> Result<(), ApiError> {
    let supply = match get_document(pool, tenant, DocType::Supply, slug).await? {
        DocumentLookup::Found(doc) => Some(doc),
        _ => None,
    };
    let name = supply.as_ref().map(crate::dashboard::supplies::order_name).unwrap_or_else(|| format!("{slug} (no longer on the site)"));
    let Some(mut order) = NewOrder::from_session(session, Some(format!("supply:{slug}")), name) else {
        return Err(ApiError::BadRequest("Checkout session without an id.".into()));
    };
    let pickup = supply.as_ref().and_then(|d| d["pickupAddress"].as_str()).unwrap_or("the yard");
    order.shipping_method = Some(format!("Pickup at {pickup}"));
    let Some(order_id) = record_order(pool, tenant, &order).await? else {
        tracing::info!(session = %order.stripe_session_id, "Checkout already recorded");
        return Ok(());
    };
    tracing::info!(order = %order_id, supply = %slug, quantity = order.quantity, "Supply order recorded");
    if let Err(e) = notify_owner(pool, email_client, config, tenant, &order).await {
        tracing::info!(error = %e, "Recorded a supply order; no notification email sent");
    }
    Ok(())
}

fn money(cents: i64, currency: &str) -> String {
    format!("${}.{:02} {}", cents / 100, cents % 100, currency.to_uppercase())
}

async fn notify_owner(
    pool: &PgPool,
    email_client: &EmailClient,
    config: &DashboardConfig,
    tenant: &TenantId,
    order: &NewOrder,
) -> Result<(), String> {
    let site = match get_document(pool, tenant, DocType::Site, SITE_KEY).await.map_err(|e| e.to_string())? {
        DocumentLookup::Found(site) => site,
        _ => return Err("tenant has no site document".into()),
    };
    let settings = &site["integrations"]["email"];
    let Some(recipient) = settings["recipient"].as_str().filter(|r| !r.trim().is_empty()) else {
        return Err("site document has no integrations.email.recipient".into());
    };
    let from_name = settings["fromName"].as_str().unwrap_or("Website");

    let subject = format!("New order: {}", order.print_name);
    let original = order.print_slug.as_deref().is_some_and(|s| s.starts_with("original:"));
    let supply = order.print_slug.as_deref().is_some_and(|s| s.starts_with("supply:"));
    let address = order.shipping_address.as_ref().map(address_lines).unwrap_or_else(|| "(none given)".into());
    let mut lines = vec![
        if original {
            format!("You sold an original: {}", order.print_name)
        } else if supply {
            format!("New order: {}", order.print_name)
        } else {
            format!("You sold a print: {}", order.print_name)
        },
        String::new(),
        if original { "It's now shown as Sold on your website.".to_string() } else { format!("Quantity: {}", order.quantity) },
        format!("Total paid: {}", money(order.amount_total_cents, &order.currency)),
    ];
    if order.shipping_cents > 0 {
        lines.push(format!("(includes shipping: {})", money(order.shipping_cents, &order.currency)));
    }
    lines.push(String::new());
    lines.push(format!("Buyer: {}", order.customer_name.as_deref().unwrap_or("(no name)")));
    if let Some(email) = &order.customer_email {
        lines.push(format!("Email: {email}"));
    }
    if let Some(phone) = &order.customer_phone {
        lines.push(format!("Phone: {phone}"));
    }
    if let Some(method) = &order.shipping_method {
        lines.push(format!("Delivery: {method}"));
    }
    lines.push(String::new());
    lines.push("Ship to:".into());
    lines.push(address);
    lines.push(String::new());
    lines.push(format!("Mark it shipped in your dashboard: {}/dashboard/orders", config.api_base_url));
    let text = lines.join("\n");

    email_client
        .send(&Email { from_name, to: recipient, subject: &subject, text: &text, reply_to: order.customer_email.as_deref() })
        .await
        .or_else(|e| match e {
            EmailError::Disabled => {
                tracing::info!("Email disabled; skipped order notification");
                Ok(())
            }
            other => Err(other.to_string()),
        })
}
