//! Public checkout, called from a website's print page (the Purchase button):
//!   POST /api/v1/checkout/{tenantId}/prints/{slug}   { "quantity": 2 }  →  { "url": "https://checkout.stripe.com/..." }
//! and from an artwork page (Buy original):
//!   POST /api/v1/checkout/{tenantId}/originals/{slug}                     →  { "url": "https://checkout.stripe.com/..." }
//! and from a supply's page (e.g. spindles, picked up at the yard; tax added by Stripe Tax):
//!   POST /api/v1/checkout/{tenantId}/supplies/{slug} { "quantity": 120 }  →  { "url": "https://checkout.stripe.com/..." }
//! and its thank-you page:
//!   GET  /api/v1/checkout/{tenantId}/sessions/{sessionId}  →  the order confirmation
//!
//! Creates a one-off Stripe Checkout Session for that many copies, with the site's
//! shipping and thank-you page. The sale is recorded by `routes::stripe_webhook`, which
//! finds the print from the session's `metadata.print` and the copies from `metadata.quantity`.
//!
//! Limited editions: the copies are held (`print_reservations`) before the checkout opens,
//! one buyer at a time per print, so the last copies can't be sold twice. An original is
//! held the same way (one of one, under `original:{slug}`), so it can't be sold twice. Stripe closes an
//! unpaid checkout after 30 minutes, and its hold ends then (or once it's paid).

use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::content::{get_document, DocType, DocumentKey, DocumentLookup, TenantId, SITE_KEY};
use crate::dashboard::orders::{copies_held, copies_sold, release_hold, NewOrder};
use crate::dashboard::prints::{
    is_limited, is_live, max_quantity, public_print, shipping_countries, shipping_option, shipping_rate_ids, success_url, PrintStripe,
};
use crate::dashboard::store::ProductStore;
use crate::dashboard::stripe::{CheckoutBranding, NewCheckout, Stripe, StripeAccount};
use crate::routes::dashboard::store::currency_of;
use crate::routes::error::ApiError;

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckoutRequest {
    quantity: u32,
}

#[tracing::instrument(name = "Print checkout", skip(pool, stripe))]
pub async fn print_checkout(
    path: web::Path<(String, String)>,
    body: web::Json<CheckoutRequest>,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&path.0).map_err(ApiError::BadRequest)?;
    let slug = DocumentKey::parse(&path.1).map_err(ApiError::BadRequest)?;
    let print = match get_document(&pool, &tenant, DocType::Print, slug.as_ref()).await? {
        DocumentLookup::Found(print) => print,
        DocumentLookup::TenantNotFound => return Err(ApiError::TenantNotFound),
        DocumentLookup::DocumentNotFound => return Err(ApiError::NotFound("print", slug.as_ref().into())),
    };
    let unavailable = || ApiError::Conflict("This print can't be bought online right now.".into());
    if !is_live(&print) {
        return Err(unavailable());
    }
    let account = stripe.account(&tenant).filter(|a| !a.is_offline()).ok_or_else(unavailable)?;
    let price_id = PrintStripe::from_print(&print).price_id.filter(|id| !account.is_stale_id(id)).ok_or_else(unavailable)?;

    // Limited editions hold their copies until the checkout is paid or closes.
    let hold = if is_limited(&print) {
        Some(hold_copies(&pool, &tenant, slug.as_ref(), &print, body.quantity).await?)
    } else {
        let sold = copies_sold(pool.get_ref(), &tenant, slug.as_ref()).await?;
        check_quantity(body.quantity, max_quantity(&print, sold))?;
        None
    };
    let hold_id = hold.map(|id| id.to_string());
    let item = CheckoutItem { kind: "print", slug: slug.as_ref(), back_path: format!("/prints/{}", slug.as_ref()), pickup: false };
    let result = open_checkout(&pool, &tenant, &item, &account, &price_id, body.quantity, hold_id.as_deref()).await;
    if result.is_err() {
        // No checkout opened: let the copies go straight away.
        if let Some(id) = &hold_id {
            release_hold(pool.get_ref(), &tenant, id).await?;
        }
    }
    let url = result?;
    tracing::info!(quantity = body.quantity, held = hold_id.is_some(), "Checkout started");
    Ok(HttpResponse::Ok().json(json!({ "url": url })))
}

/// How long Stripe keeps an unpaid checkout open (its shortest allowed is 30 minutes).
const CHECKOUT_MINUTES: i64 = 31;
/// A hold outlives its checkout a little, so a payment made in the last moment (whose
/// webhook may arrive a few minutes late) is still covered.
const HOLD_MINUTES: i64 = 45;

fn check_quantity(quantity: u32, max: i64) -> Result<(), ApiError> {
    if quantity == 0 || i64::from(quantity) > max {
        let message = if max == 1 { "Only 1 copy can be bought.".to_string() } else { format!("Choose between 1 and {max} copies.") };
        return Err(ApiError::BadRequest(message));
    }
    Ok(())
}

/// Hold `quantity` copies of a limited edition, counting copies sold and copies held by
/// other checkouts. Buyers of the same print take turns (a database lock), so two can't
/// both get the last copy.
async fn hold_copies(pool: &PgPool, tenant: &TenantId, slug: &str, print: &Value, quantity: u32) -> Result<uuid::Uuid, ApiError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("print-copies/{}/{slug}", tenant.as_ref()))
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM print_reservations WHERE expires_at < now() - interval '1 day'").execute(&mut *tx).await?;
    let sold = copies_sold(&mut *tx, tenant, slug).await?;
    if max_quantity(print, sold) == 0 {
        return Err(ApiError::Conflict("Sorry, this print has sold out.".into()));
    }
    let held = copies_held(&mut *tx, tenant, slug).await?;
    let max = max_quantity(print, sold + held);
    if max == 0 {
        return Err(ApiError::Conflict(
            "The last copies are in other buyers' checkouts right now. Any that aren't paid for are released within 30 minutes, so please try again soon."
                .into(),
        ));
    }
    check_quantity(quantity, max)?;
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO print_reservations (id, tenant_id, print_slug, quantity, expires_at)
         VALUES ($1, $2, $3, $4, now() + make_interval(mins => $5))",
    )
    .bind(id)
    .bind(tenant.as_ref())
    .bind(slug)
    .bind(quantity as i32)
    .bind(HOLD_MINUTES as i32)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// What a checkout sells: a print or an original (its metadata key, `print` or `original`),
/// and the site page to go back to if the buyer cancels.
struct CheckoutItem<'a> {
    kind: &'static str,
    slug: &'a str,
    back_path: String,
    /// Picked up, not shipped: no shipping options or address; a phone number and billing
    /// address instead, and Stripe Tax adds the tax.
    pickup: bool,
}

/// Reservations for originals share the prints' table, keyed apart from any print.
pub fn original_key(slug: &str) -> String {
    format!("original:{slug}")
}

/// POST /api/v1/checkout/{tenantId}/originals/{slug} → { url }: buy the original painting.
/// Only when it's offered online (a price in the dashboard) and not sold or in someone
/// else's checkout.
#[tracing::instrument(name = "Original checkout", skip(pool, stripe))]
pub async fn original_checkout(
    path: web::Path<(String, String)>,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&path.0).map_err(ApiError::BadRequest)?;
    let slug = DocumentKey::parse(&path.1).map_err(ApiError::BadRequest)?;
    let product = match get_document(&pool, &tenant, DocType::Product, slug.as_ref()).await? {
        DocumentLookup::Found(product) => product,
        DocumentLookup::TenantNotFound => return Err(ApiError::TenantNotFound),
        DocumentLookup::DocumentNotFound => return Err(ApiError::NotFound("artwork", slug.as_ref().into())),
    };
    let unavailable = || ApiError::Conflict("This painting can't be bought online right now.".into());
    if product["availability"]["status"] == "sold" {
        return Err(ApiError::Conflict("Sorry, this painting has been sold.".into()));
    }
    let store = ProductStore::from_product(&product);
    let item = store.original.filter(|o| o.active && store.original_available).ok_or_else(unavailable)?;
    let account = stripe.account(&tenant).filter(|a| !a.is_offline()).ok_or_else(unavailable)?;
    if account.is_stale_id(&item.stripe_price_id) {
        return Err(unavailable());
    }

    let hold = hold_original(&pool, &tenant, slug.as_ref()).await?.to_string();
    let checkout = CheckoutItem { kind: "original", slug: slug.as_ref(), back_path: format!("/products/{}", slug.as_ref()), pickup: false };
    let result = open_checkout(&pool, &tenant, &checkout, &account, &item.stripe_price_id, 1, Some(&hold)).await;
    if result.is_err() {
        release_hold(pool.get_ref(), &tenant, &hold).await?;
    }
    let url = result?;
    tracing::info!("Original checkout started");
    Ok(HttpResponse::Ok().json(json!({ "url": url })))
}

/// Hold the original for one buyer's checkout: refused if it's already held. (Sold is the
/// artwork's own status, checked before; offering it again from the dashboard clears it.)
async fn hold_original(pool: &PgPool, tenant: &TenantId, slug: &str) -> Result<uuid::Uuid, ApiError> {
    let key = original_key(slug);
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("print-copies/{}/{key}", tenant.as_ref()))
        .execute(&mut *tx)
        .await?;
    if copies_held(&mut *tx, tenant, &key).await? > 0 {
        return Err(ApiError::Conflict(
            "Someone is buying this painting right now. If they don't finish, it's available again within 30 minutes.".into(),
        ));
    }
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO print_reservations (id, tenant_id, print_slug, quantity, expires_at)
         VALUES ($1, $2, $3, 1, now() + make_interval(mins => $4))",
    )
    .bind(id)
    .bind(tenant.as_ref())
    .bind(&key)
    .bind(HOLD_MINUTES as i32)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// POST /api/v1/checkout/{tenantId}/supplies/{slug} { quantity } → { url }: buy that many of a
/// supply (e.g. spindles) at its price, tax added at checkout, picked up at its address.
#[tracing::instrument(name = "Supply checkout", skip(pool, stripe))]
pub async fn supply_checkout(
    path: web::Path<(String, String)>,
    body: web::Json<CheckoutRequest>,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&path.0).map_err(ApiError::BadRequest)?;
    let slug = DocumentKey::parse(&path.1).map_err(ApiError::BadRequest)?;
    let supply = match get_document(&pool, &tenant, DocType::Supply, slug.as_ref()).await? {
        DocumentLookup::Found(doc) => doc,
        DocumentLookup::TenantNotFound => return Err(ApiError::TenantNotFound),
        DocumentLookup::DocumentNotFound => return Err(ApiError::NotFound("item", slug.as_ref().into())),
    };
    let unavailable = || ApiError::Conflict("This can't be bought online right now.".into());
    if !supply["active"].as_bool().unwrap_or(false) {
        return Err(unavailable());
    }
    let account = stripe.account(&tenant).filter(|a| !a.is_offline()).ok_or_else(unavailable)?;
    let price_id = crate::dashboard::supplies::SupplyStripe::from_supply(&supply)
        .price_id
        .filter(|id| !account.is_stale_id(id))
        .ok_or_else(unavailable)?;
    let max = supply["maxQuantity"].as_i64().unwrap_or(i64::from(crate::dashboard::supplies::DEFAULT_MAX_QUANTITY));
    check_quantity(body.quantity, max)?;
    let item = CheckoutItem { kind: "supply", slug: slug.as_ref(), back_path: format!("/shop/{}", slug.as_ref()), pickup: true };
    let url = open_checkout(&pool, &tenant, &item, &account, &price_id, body.quantity, None).await?;
    tracing::info!(quantity = body.quantity, "Supply checkout started");
    Ok(HttpResponse::Ok().json(json!({ "url": url })))
}

/// The Stripe checkout page for `quantity` of an item; `hold` rides along in its metadata so
/// the webhook can end the hold when it's paid or expires.
async fn open_checkout(
    pool: &PgPool,
    tenant: &TenantId,
    item: &CheckoutItem<'_>,
    account: &StripeAccount<'_>,
    price_id: &str,
    quantity: u32,
    hold: Option<&str>,
) -> Result<String, ApiError> {
    let unavailable = || ApiError::Conflict("This can't be bought online right now.".into());

    let site = match get_document(pool, tenant, DocType::Site, SITE_KEY).await? {
        DocumentLookup::Found(site) => site,
        _ => return Err(ApiError::TenantNotFound),
    };
    // Back to the site afterwards (or the local one, in development).
    let base = account.return_base_url(&site).ok_or_else(unavailable)?;
    let success = success_url(&base);
    let cancel = format!("{base}{}", item.back_path);
    let currency = currency_of(&site);
    // Every shipping option the site offers (e.g. shipping, hand delivery, pickup), unless
    // it's picked up.
    let shipping: Vec<String> = if item.pickup {
        Vec::new()
    } else {
        shipping_rate_ids(&site, &currency).into_iter().filter(|id| !account.is_stale_id(id)).collect()
    };
    let countries = if item.pickup { Vec::new() } else { shipping_countries(&site) };
    let branding = checkout_branding(&site);
    let mut metadata = vec![("tenant", tenant.as_ref()), (item.kind, item.slug)];
    if let Some(hold) = hold {
        metadata.push(("reservation", hold));
    }

    let url = account
        .create_checkout_session(&NewCheckout {
            price_id,
            quantity,
            shipping_countries: &countries,
            shipping_rates: &shipping,
            success_url: &success,
            cancel_url: &cancel,
            metadata: &metadata,
            branding: Some(&branding),
            expires_at: Some(chrono::Utc::now().timestamp() + CHECKOUT_MINUTES * 60),
            automatic_tax: item.pickup,
            collect_phone: item.pickup,
            collect_billing_address: item.pickup,
        })
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Couldn't create a Stripe checkout");
            ApiError::Upstream("Checkout couldn't be started. Please try again in a moment.".into())
        })?
        .ok_or_else(unavailable)?;
    Ok(url)
}

/// GET /api/v1/checkout/{tenantId}/sessions/{sessionId} → the order confirmation shown on
/// the site's thank-you page (Stripe adds `?session_id=` to it):
/// `{ reference, paid, print: { slug, name, image } | null, quantity, currency, subtotalCents,
///    shippingCents, shippingMethod, shippingDescription, taxCents, totalCents, email, shipTo }`.
/// The session id is unguessable and only the buyer is sent it, so it acts as the key.
#[tracing::instrument(name = "Order confirmation", skip(pool, stripe))]
pub async fn order_confirmation(
    path: web::Path<(String, String)>,
    pool: web::Data<PgPool>,
    stripe: web::Data<Stripe>,
) -> Result<HttpResponse, ApiError> {
    let tenant = TenantId::parse(&path.0).map_err(ApiError::BadRequest)?;
    let session_id = path.1.trim();
    let not_found = || ApiError::NotFound("order", session_id.to_string());
    // Each site has its own Stripe account, so a session found with its key is its own.
    let account = stripe.account(&tenant).filter(|a| !a.is_offline()).ok_or_else(not_found)?;
    let session = account
        .get_checkout_session(session_id)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Couldn't read a checkout from Stripe");
            ApiError::Upstream("The order couldn't be loaded right now.".into())
        })?
        .ok_or_else(not_found)?;

    // Which print: the checkout's metadata (Purchase button), else its payment link.
    let mut print = match session["metadata"]["print"].as_str() {
        Some(slug) => match get_document(&pool, &tenant, DocType::Print, slug).await? {
            DocumentLookup::Found(doc) => Some(doc),
            _ => None,
        },
        None => None,
    };
    if print.is_none() {
        if let Some(link) = session["payment_link"].as_str() {
            let row: Option<(Value,)> = sqlx::query_as(
                "SELECT data FROM documents WHERE tenant_id = $1 AND doc_type = 'print' AND data->'stripe'->>'paymentLinkId' = $2",
            )
            .bind(tenant.as_ref())
            .bind(link)
            .fetch_optional(pool.get_ref())
            .await?;
            print = row.map(|(doc,)| doc);
        }
    }
    // An original painting bought from its artwork page.
    let original = match session["metadata"]["original"].as_str() {
        Some(slug) => match get_document(&pool, &tenant, DocType::Product, slug).await? {
            DocumentLookup::Found(doc) => Some(doc),
            _ => None,
        },
        None => None,
    };
    // Building supplies (e.g. spindles), picked up at the yard.
    let supply = match session["metadata"]["supply"].as_str() {
        Some(slug) => match get_document(&pool, &tenant, DocType::Supply, slug).await? {
            DocumentLookup::Found(doc) => Some(doc),
            _ => None,
        },
        None => None,
    };
    let item = match (&print, &original) {
        _ if supply.is_some() => {
            let doc = supply.as_ref().expect("checked");
            json!({ "slug": doc["slug"], "name": crate::dashboard::supplies::order_name(doc), "image": doc["images"].get(0).cloned().unwrap_or(Value::Null), "supply": true })
        }
        (_, Some(product)) => json!({
            "slug": product["slug"],
            "name": original_name(product),
            "image": product["images"].get(0).cloned().unwrap_or(Value::Null),
            "original": true,
        }),
        (Some(doc), _) => {
            let painting = match get_document(&pool, &tenant, DocType::Product, doc["painting"].as_str().unwrap_or_default()).await? {
                DocumentLookup::Found(p) => p,
                _ => Value::Null,
            };
            let public = public_print(doc, &painting);
            let image = public["images"].get(0).cloned().filter(|i| i.is_object()).unwrap_or_else(|| public["artwork"]["image"].clone());
            json!({ "slug": public["slug"], "name": public["name"], "image": image })
        }
        (None, None) => Value::Null,
    };

    let order = NewOrder::from_session(&session, None, String::new()).ok_or_else(not_found)?;
    // The chosen shipping option (e.g. "Free local pickup") and its description (where to pick up).
    let shipping = match &order.shipping_rate_id {
        Some(rate_id) => match get_document(&pool, &tenant, DocType::Site, SITE_KEY).await? {
            DocumentLookup::Found(site) => shipping_option(&site, rate_id),
            _ => None,
        },
        None => None,
    };
    let (shipping_method, shipping_description) = match (shipping, &supply) {
        (_, Some(doc)) => (Some("Pickup".to_string()), doc["pickupAddress"].as_str().map(str::to_string)),
        (Some(s), _) => (Some(s.label), s.description),
        (None, None) => (None, None),
    };
    let status = session["payment_status"].as_str().unwrap_or_default();
    let reference: String = order.stripe_session_id.chars().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect();
    let body = json!({
        "reference": reference.to_uppercase(),
        "paid": status == "paid" || status == "no_payment_required",
        "print": item,
        "quantity": order.quantity,
        "currency": order.currency.to_uppercase(),
        "subtotalCents": session["amount_subtotal"].as_i64().unwrap_or(order.amount_total_cents),
        "shippingCents": order.shipping_cents,
        "shippingMethod": shipping_method,
        "shippingDescription": shipping_description,
        "taxCents": session["total_details"]["amount_tax"].as_i64().unwrap_or(0),
        "totalCents": order.amount_total_cents,
        "email": order.customer_email,
        "shipTo": order.shipping_address,
        // When the checkout was started (unix seconds), for the downloadable receipt.
        "created": session["created"].as_i64(),
    });
    Ok(HttpResponse::Ok().insert_header((actix_web::http::header::CACHE_CONTROL, "no-store")).json(body))
}

/// "Mount Pleasant (original painting)"
pub fn original_name(product: &Value) -> String {
    format!("{} (original painting)", product["title"].as_str().unwrap_or("Painting"))
}

/// Stripe's checkout page dressed like the site: its paper background, its text colour on
/// the Pay button, rounded corners, a serif, its name and its favicon. Colours fall back to
/// the site's defaults when the theme doesn't set them (or sets something Stripe won't take).
pub fn checkout_branding(site: &Value) -> CheckoutBranding {
    let colors = &site["theme"]["colors"];
    let hex = |key: &str, default: &str| {
        colors[key]
            .as_str()
            .map(str::trim)
            .filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit()))
            .unwrap_or(default)
            .to_uppercase()
    };
    let site_url = site["url"].as_str().unwrap_or_default().trim().trim_end_matches('/');
    let icon_url = site["favicons"]["png96"]
        .as_str()
        .filter(|_| site_url.starts_with("https://"))
        .map(|path| if path.starts_with("https://") { path.to_string() } else { format!("{site_url}/{}", path.trim_start_matches('/')) });
    CheckoutBranding {
        background_color: hex("paper", "#EDEDED"),
        button_color: hex("textPrimary", "#000000"),
        border_style: "rounded",
        // The site's serif (Inria Serif) isn't one of Stripe's fonts; Lora is the closest.
        font_family: "lora",
        display_name: site["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).map(str::to_string),
        icon_url,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkout_looks_like_the_site() {
        let site = json!({
            "name": "Sahil Sian", "url": "https://siansahil.com/",
            "theme": { "colors": { "paper": "#ededed", "textPrimary": "#000000" } },
            "favicons": { "png96": "/favicon-96x96.png" }
        });
        let b = checkout_branding(&site);
        assert_eq!(b.background_color, "#EDEDED");
        assert_eq!(b.button_color, "#000000");
        assert_eq!(b.display_name.as_deref(), Some("Sahil Sian"));
        assert_eq!(b.icon_url.as_deref(), Some("https://siansahil.com/favicon-96x96.png"));

        // Odd theme values fall back to the defaults; no https site, no icon.
        let bare = checkout_branding(&json!({ "theme": { "colors": { "paper": "grey" } }, "url": "http://localhost" }));
        assert_eq!(bare.background_color, "#EDEDED");
        assert!(bare.icon_url.is_none() && bare.display_name.is_none());
    }
}
