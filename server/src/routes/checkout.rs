//! Public checkout, called from a website's print page (the Purchase button):
//!   POST /api/v1/checkout/{tenantId}/prints/{slug}   { "quantity": 2 }  →  { "url": "https://checkout.stripe.com/..." }
//! and its thank-you page:
//!   GET  /api/v1/checkout/{tenantId}/sessions/{sessionId}  →  the order confirmation
//!
//! Creates a one-off Stripe Checkout Session for that many copies, with the site's
//! shipping and thank-you page. The sale is recorded by `routes::stripe_webhook`, which
//! finds the print from the session's `metadata.print` and the copies from `metadata.quantity`.

use actix_web::{web, HttpResponse};
use serde_json::{json, Value};
use sqlx::PgPool;

use crate::content::{get_document, DocType, DocumentKey, DocumentLookup, TenantId, SITE_KEY};
use crate::dashboard::orders::{copies_sold, NewOrder};
use crate::dashboard::prints::{
    is_live, max_quantity, public_print, shipping_countries, shipping_option, shipping_rate_ids, success_url, PrintStripe,
};
use crate::dashboard::stripe::{CheckoutBranding, NewCheckout, Stripe};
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

    let sold = copies_sold(pool.get_ref(), &tenant, slug.as_ref()).await?;
    let max = max_quantity(&print, sold);
    if max == 0 {
        return Err(ApiError::Conflict("Sorry, this print has sold out.".into()));
    }
    if body.quantity == 0 || i64::from(body.quantity) > max {
        let message = if max == 1 { "Only 1 copy can be bought.".to_string() } else { format!("Choose between 1 and {max} copies.") };
        return Err(ApiError::BadRequest(message));
    }

    let site = match get_document(&pool, &tenant, DocType::Site, SITE_KEY).await? {
        DocumentLookup::Found(site) => site,
        _ => return Err(ApiError::TenantNotFound),
    };
    // Back to the site afterwards (or the local one, in development).
    let base = account.return_base_url(&site).ok_or_else(unavailable)?;
    let success = success_url(&base);
    let cancel = format!("{base}/prints/{}", slug.as_ref());
    let currency = currency_of(&site);
    // Every shipping option the site offers (e.g. shipping, hand delivery, pickup).
    let shipping: Vec<String> =
        shipping_rate_ids(&site, &currency).into_iter().filter(|id| !account.is_stale_id(id)).collect();
    let countries = shipping_countries(&site);
    let branding = checkout_branding(&site);

    let url = account
        .create_checkout_session(&NewCheckout {
            price_id: &price_id,
            quantity: body.quantity,
            shipping_countries: &countries,
            shipping_rates: &shipping,
            success_url: &success,
            cancel_url: &cancel,
            metadata: &[("tenant", tenant.as_ref()), ("print", slug.as_ref())],
            branding: Some(&branding),
        })
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "Couldn't create a Stripe checkout");
            ApiError::Upstream("Checkout couldn't be started. Please try again in a moment.".into())
        })?
        .ok_or_else(unavailable)?;
    tracing::info!(quantity = body.quantity, "Checkout started");
    Ok(HttpResponse::Ok().json(json!({ "url": url })))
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
    let item = match &print {
        Some(doc) => {
            let painting = match get_document(&pool, &tenant, DocType::Product, doc["painting"].as_str().unwrap_or_default()).await? {
                DocumentLookup::Found(p) => p,
                _ => Value::Null,
            };
            let public = public_print(doc, &painting);
            let image = public["images"].get(0).cloned().filter(|i| i.is_object()).unwrap_or_else(|| public["artwork"]["image"].clone());
            json!({ "slug": public["slug"], "name": public["name"], "image": image })
        }
        None => Value::Null,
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
    let (shipping_method, shipping_description) = match shipping {
        Some(s) => (Some(s.label), s.description),
        None => (None, None),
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
