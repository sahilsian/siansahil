//! Prints: their own `print` documents, each linked to one painting (a `product`)
//! and sold through a Stripe payment link.
//!
//! Stored shape:
//! ```json
//! { "$type": "print", "slug": "mount-pleasant-archival",
//!   "painting": "mount-pleasant", "title": "Archival Limited Edition",
//!   "size": { "width": 24, "height": 36, "unit": "in" }, "editionSize": 15,
//!   "priceCents": 18000, "currency": "cad", "description": "...", "images": [...],
//!   "forSale": true, "comingSoon": false, "soldOut": false, "stripe": { ... } }
//! ```
//! `soldOut` is set once a limited edition's last copy sells (see `routes::stripe_webhook`);
//! the website then shows "Sold out" instead of Buy. `comingSoon` lets a drop be prepared:
//! the print is shown with "Coming soon" and can't be bought (its payment link is off)
//! until it's switched off.

use serde_json::{json, Map, Value};

use super::products::{image, text, ImageInput, SizeInput};
use super::stripe::{NewPaymentLink, StripeAccount, StripeError};

pub const MAX_IMAGES: usize = 20;
/// Largest limited edition (and a sanity cap for Stripe's purchase limit).
pub const MAX_EDITION: u32 = 10_000;

/// What the dashboard sends for one print.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrintInput {
    /// The painting's slug.
    pub painting: String,
    /// e.g. "Archival Limited Edition".
    pub title: String,
    pub size: SizeInput,
    /// Copies in the edition; `None` = open edition.
    #[serde(default)]
    pub edition_size: Option<u32>,
    pub price_cents: i64,
    #[serde(default)]
    pub description: String,
    /// Mockups etc. Empty = the website uses the painting's photo.
    #[serde(default)]
    pub images: Vec<ImageInput>,
    #[serde(default = "yes")]
    pub for_sale: bool,
    /// Shown but not buyable yet (a drop being prepared). The dashboard starts new prints with it on.
    #[serde(default)]
    pub coming_soon: bool,
    /// Shown under Purchase / Coming soon, e.g. "Only available from June 1 to June 14."
    #[serde(default)]
    pub drop_description: String,
    /// When a coming-soon print goes on sale by itself (an RFC 3339 time, e.g.
    /// "2026-12-08T17:00:00Z"); only kept while `coming_soon` is on.
    #[serde(default)]
    pub release_at: Option<String>,
}

/// A print whose drop hasn't happened yet.
pub fn is_coming_soon(print: &Value) -> bool {
    print["comingSoon"].as_bool().unwrap_or(false)
}

/// Most copies one checkout may buy.
pub const MAX_QUANTITY: i64 = 10;

/// On sale right now: for sale, not sold out, not coming soon, and set up in Stripe.
pub fn is_live(print: &Value) -> bool {
    print["forSale"].as_bool().unwrap_or(false)
        && !print["soldOut"].as_bool().unwrap_or(false)
        && !is_coming_soon(print)
        && print["stripe"]["active"].as_bool().unwrap_or(false)
}

/// How many copies one checkout may buy, given `sold` so far: what's left of a limited
/// edition, capped at `MAX_QUANTITY`.
pub fn max_quantity(print: &Value, sold: i64) -> i64 {
    match print["editionSize"].as_i64() {
        Some(edition) => (edition - sold).clamp(0, MAX_QUANTITY),
        None => MAX_QUANTITY,
    }
}

/// A print with a number of copies is a limited edition; without one, an open edition.
pub fn is_limited(print: &Value) -> bool {
    print["editionSize"].as_u64().is_some_and(|n| n > 0)
}

/// How one painting's prints are listed: limited editions first, then smallest first.
pub fn print_order(a: &Value, b: &Value) -> std::cmp::Ordering {
    let area = |p: &Value| p["size"]["width"].as_f64().unwrap_or_default() * p["size"]["height"].as_f64().unwrap_or_default();
    is_limited(b)
        .cmp(&is_limited(a))
        .then_with(|| area(a).total_cmp(&area(b)))
        .then_with(|| a["priceCents"].as_i64().cmp(&b["priceCents"].as_i64()))
        .then_with(|| a["slug"].as_str().cmp(&b["slug"].as_str()))
}

/// Like [`print_order`], but the painting's default print (its `defaultPrint`) comes first.
pub fn print_order_with_default(default: Option<&str>) -> impl Fn(&Value, &Value) -> std::cmp::Ordering {
    move |a, b| {
        let is_default = |p: &Value| default.is_some() && p["slug"].as_str() == default;
        is_default(b).cmp(&is_default(a)).then_with(|| print_order(a, b))
    }
}

/// The size options shown on a print page: every print of the same painting that's for
/// sale, the painting's default print first, then limited editions, then smallest first
/// (see [`print_order_with_default`]), as
/// `{ slug, sizeLabel, editionSize?, priceCents, soldOut, comingSoon }` (`editionSize`
/// only for a limited edition).
pub fn size_options<'a>(painting: &str, default: Option<&str>, prints: impl IntoIterator<Item = &'a Value>) -> Vec<Value> {
    let mut options: Vec<&Value> =
        prints.into_iter().filter(|p| p["painting"] == painting && p["forSale"].as_bool().unwrap_or(false)).collect();
    let order = print_order_with_default(default);
    options.sort_by(|a, b| order(a, b));
    options
        .into_iter()
        .map(|p| {
            let mut option = json!({
                "slug": p["slug"],
                "sizeLabel": size_label(&p["size"]),
                "priceCents": p["priceCents"],
                "currency": p["currency"],
                "soldOut": p["soldOut"].as_bool().unwrap_or(false),
                "comingSoon": is_coming_soon(p),
            });
            if is_limited(p) {
                option["editionSize"] = p["editionSize"].clone();
            }
            option
        })
        .collect()
}

fn yes() -> bool {
    true
}

/// Validate `input` and merge it onto `existing` (or a new document). Stripe
/// state (`stripe`, `buyUrl`) is left as it was; `sync` updates it.
pub fn build_print(slug: &str, input: &PrintInput, existing: Option<&Value>, media_base: &str) -> Result<Value, String> {
    let mut doc: Map<String, Value> = existing.and_then(Value::as_object).cloned().unwrap_or_default();
    doc.insert("$type".into(), json!("print"));
    doc.insert("slug".into(), json!(slug));
    doc.insert("painting".into(), json!(text("Painting", &input.painting, 1, 128)?));
    doc.insert("title".into(), json!(text("Print name", &input.title, 1, 200)?));

    let ok = |v: f64| v.is_finite() && (1.0..=1000.0).contains(&v);
    if !ok(input.size.width) || !ok(input.size.height) {
        return Err("The print size must be between 1 and 1000 inches each way.".into());
    }
    let round = |v: f64| (v * 100.0).round() / 100.0;
    doc.insert("size".into(), json!({ "width": round(input.size.width), "height": round(input.size.height), "unit": "in" }));

    match input.edition_size {
        None => {
            doc.remove("editionSize");
        }
        Some(n) if (1..=MAX_EDITION).contains(&n) => {
            doc.insert("editionSize".into(), json!(n));
        }
        Some(_) => return Err(format!("The edition must be between 1 and {MAX_EDITION} copies (or leave it empty).")),
    }

    if !(100..=10_000_000).contains(&input.price_cents) {
        return Err("The price must be between $1 and $100,000.".into());
    }
    doc.insert("priceCents".into(), json!(input.price_cents));

    let description = text("Description", &input.description, 0, 50_000)?;
    if description.is_empty() {
        doc.remove("description");
    } else {
        doc.insert("description".into(), json!(description));
    }

    // A release time only means something for a print that's coming soon.
    match input.release_at.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(at) if input.coming_soon => {
            let at = chrono::DateTime::parse_from_rfc3339(at)
                .map_err(|_| "The release date isn't a valid date and time.".to_string())?
                .with_timezone(&chrono::Utc);
            doc.insert("releaseAt".into(), json!(at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)));
        }
        _ => {
            doc.remove("releaseAt");
        }
    }

    let drop_description = text("Print drop description", &input.drop_description, 0, 2_000)?;
    if drop_description.is_empty() {
        doc.remove("dropDescription");
    } else {
        doc.insert("dropDescription".into(), json!(drop_description));
    }

    if input.images.len() > MAX_IMAGES {
        return Err(format!("A print can have at most {MAX_IMAGES} images."));
    }
    let images = input.images.iter().map(|i| image(i, media_base)).collect::<Result<Vec<_>, _>>()?;
    doc.insert("images".into(), Value::Array(images));
    doc.insert("forSale".into(), json!(input.for_sale));
    doc.insert("comingSoon".into(), json!(input.coming_soon));
    Ok(Value::Object(doc))
}

/// "Mount Pleasant | Archival Limited Edition 24 x 36": how a print is named
/// everywhere (website lists, Stripe checkout, receipts).
pub fn display_name(print: &Value, painting_title: &str) -> String {
    let title = print["title"].as_str().unwrap_or_default();
    format!("{painting_title} | {title} {}", size_label(&print["size"]))
}

/// `{ width: 24, height: 36 }` → "24 x 36".
pub fn size_label(size: &Value) -> String {
    let n = |v: &Value| {
        let f = v.as_f64().unwrap_or_default();
        if f.fract() == 0.0 { format!("{}", f as i64) } else { format!("{f}") }
    };
    format!("{} x {}", n(&size["width"]), n(&size["height"]))
}

/// What's in Stripe for one print.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintStripe {
    #[serde(default)]
    pub product_id: Option<String>,
    #[serde(default)]
    pub price_id: Option<String>,
    #[serde(default)]
    pub price_cents: Option<i64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub payment_link_id: Option<String>,
    #[serde(default)]
    pub payment_link_url: Option<String>,
    /// The price, limit, shipping rates and thank-you page the current payment link was made with.
    #[serde(default)]
    pub link_price_id: Option<String>,
    #[serde(default)]
    pub link_limit: Option<u32>,
    /// Before shipping options: the one rate a link was made with (read only, so older
    /// links are remade with the site's options).
    #[serde(default, skip_serializing)]
    pub link_shipping_rate: Option<String>,
    #[serde(default)]
    pub link_shipping_rates: Vec<String>,
    #[serde(default)]
    pub link_success_url: Option<String>,
    /// The product and payment link are live.
    #[serde(default)]
    pub active: bool,
}

impl PrintStripe {
    pub fn from_print(print: &Value) -> Self {
        serde_json::from_value(print["stripe"].clone()).unwrap_or_default()
    }

    pub fn has_stripe_items(&self) -> bool {
        self.product_id.is_some() || self.payment_link_id.is_some()
    }
}

/// What should be on sale.
pub struct Wanted<'a> {
    pub name: &'a str,
    pub image: Option<&'a str>,
    pub price_cents: i64,
    pub currency: &'a str,
    pub limit: Option<u32>,
    pub shipping_countries: &'a [String],
    /// The site's shipping options (Stripe shipping rates), in the order buyers see them.
    pub shipping_rates: &'a [String],
    /// Where buyers land after paying (the site's thank-you page).
    pub success_url: Option<&'a str>,
    pub tenant: &'a str,
    pub slug: &'a str,
}

/// Make Stripe match `wanted` (`None` = take it off sale). `state` is updated as
/// each step succeeds, so a failure part-way still leaves an accurate record.
pub async fn sync(account: &StripeAccount<'_>, state: &mut PrintStripe, wanted: Option<&Wanted<'_>>) -> Result<(), StripeError> {
    // Set up in local test mode, now with a real key: those ids exist nowhere in
    // Stripe, so start over and create the real product and link.
    let stale = |id: &Option<String>| id.as_deref().is_some_and(|id| account.is_stale_id(id));
    if stale(&state.product_id) || stale(&state.payment_link_id) {
        *state = PrintStripe::default();
    }
    if let Some(rate) = wanted.and_then(|w| w.shipping_rates.iter().find(|r| account.is_stale_id(r))) {
        return Err(StripeError(format!(
            "a shipping option ({rate}) was set up in test mode. Save the shipping options again so they're created in Stripe"
        )));
    }
    let Some(w) = wanted else {
        if let (Some(link), true) = (&state.payment_link_id, state.active) {
            account.set_payment_link_active(link, false).await?;
        }
        if let (Some(product), true) = (&state.product_id, state.active) {
            account.set_product_active(product, false).await?;
        }
        state.active = false;
        return Ok(());
    };

    // A currency change needs a fresh product (prices can't change currency).
    if state.product_id.is_some() && state.currency.as_deref() != Some(w.currency) {
        if let Some(product) = state.product_id.take() {
            account.set_product_active(&product, false).await?;
        }
        state.price_id = None;
        state.price_cents = None;
    }

    match state.product_id.clone() {
        None => {
            let metadata = [("tenant", w.tenant), ("print", w.slug)];
            let (product, price) = account.create_product(w.name, w.image, &metadata, w.currency, w.price_cents).await?;
            state.product_id = Some(product);
            state.price_id = Some(price);
            state.price_cents = Some(w.price_cents);
            state.currency = Some(w.currency.to_string());
        }
        Some(product) => {
            if !state.active {
                account.set_product_active(&product, true).await?;
            }
            account.rename_product(&product, w.name).await?;
            if state.price_cents != Some(w.price_cents) {
                let price = account.change_price(&product, state.price_id.as_deref(), w.currency, w.price_cents).await?;
                state.price_id = Some(price);
                state.price_cents = Some(w.price_cents);
            }
        }
    }

    // Payment links can't change price, limit, shipping or redirect: make a new one when any changed.
    let link_current = state.payment_link_id.is_some()
        && state.link_price_id == state.price_id
        && state.link_limit == w.limit
        && state.link_shipping_rates.as_slice() == w.shipping_rates
        && state.link_success_url.as_deref() == w.success_url;
    if link_current {
        if !state.active {
            account.set_payment_link_active(state.payment_link_id.as_deref().unwrap_or_default(), true).await?;
        }
    } else {
        if let Some(old) = state.payment_link_id.take() {
            account.set_payment_link_active(&old, false).await?;
            state.payment_link_url = None;
        }
        let price = state.price_id.clone().unwrap_or_default();
        let metadata = [("tenant", w.tenant), ("print", w.slug)];
        let link = account
            .create_payment_link(&NewPaymentLink {
                price_id: &price,
                limit: w.limit,
                shipping_countries: w.shipping_countries,
                shipping_rates: w.shipping_rates,
                success_url: w.success_url,
                metadata: &metadata,
            })
            .await?;
        state.payment_link_id = Some(link.id);
        state.payment_link_url = link.url;
        state.link_price_id = state.price_id.clone();
        state.link_limit = w.limit;
        state.link_shipping_rate = None;
        state.link_shipping_rates = w.shipping_rates.to_vec();
        state.link_success_url = w.success_url.map(str::to_string);
    }
    state.active = true;
    Ok(())
}

/// Countries a print can ship to: the site's `store.shippingCountries`, else Canada and the US.
pub fn shipping_countries(site: &Value) -> Vec<String> {
    let configured: Vec<String> = site["store"]["shippingCountries"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .filter(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_alphabetic()))
                .map(str::to_uppercase)
                .collect()
        })
        .unwrap_or_default();
    if configured.is_empty() { vec!["CA".into(), "US".into()] } else { configured }
}

/// One shipping option buyers choose from at checkout (`store.shippingOptions[]` in the
/// site document): `{ "label": "Local pickup", "amountCents": 0, "description": "From the
/// studio at ...", "stripe": { "rateId", ... } }`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shipping {
    pub label: String,
    pub amount_cents: i64,
    /// Shown with the option on the website (Stripe's checkout only shows the label):
    /// e.g. where to pick up, or how long delivery takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub stripe: Option<ShippingRate>,
}

/// The Stripe shipping rate made for `Shipping` (rates can't be edited, so this
/// records what it charges, to tell when a new one is needed).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShippingRate {
    pub rate_id: String,
    pub label: String,
    pub amount_cents: i64,
    pub currency: String,
}

/// Most shipping options Stripe shows at checkout.
pub const MAX_SHIPPING_OPTIONS: usize = 5;

/// The site's shipping options, in order: `store.shippingOptions`, else the single
/// `store.shipping` charge sites had before options.
pub fn shipping_options(site: &Value) -> Vec<Shipping> {
    match site["store"]["shippingOptions"].as_array() {
        Some(list) => list.iter().filter_map(|o| serde_json::from_value(o.clone()).ok()).collect(),
        None => serde_json::from_value(site["store"]["shipping"].clone()).ok().into_iter().collect(),
    }
}

/// The Stripe rate ids of the site's options in `currency`, in order.
pub fn shipping_rate_ids(site: &Value, currency: &str) -> Vec<String> {
    shipping_options(site)
        .into_iter()
        .filter_map(|o| o.stripe)
        .filter(|r| r.currency == currency)
        .map(|r| r.rate_id)
        .collect()
}

/// The shipping option a Stripe rate id belongs to.
pub fn shipping_option(site: &Value, rate_id: &str) -> Option<Shipping> {
    shipping_options(site).into_iter().find(|o| o.stripe.as_ref().is_some_and(|r| r.rate_id == rate_id))
}

/// The name of the shipping option a Stripe rate id belongs to (e.g. "Local pickup").
pub fn shipping_label(site: &Value, rate_id: &str) -> Option<String> {
    shipping_option(site, rate_id).map(|o| o.label)
}

/// The site's shipping options without Stripe ids, as `[{ label, amountCents, description? }]`
/// (for the dashboard and the website's print pages).
pub fn shipping_summary(site: &Value) -> Vec<Value> {
    shipping_options(site)
        .into_iter()
        .map(|s| {
            let mut option = json!({ "label": s.label, "amountCents": s.amount_cents });
            if let Some(description) = s.description {
                option["description"] = json!(description);
            }
            option
        })
        .collect()
}

/// The thank-you page buyers land on after paying (Stripe fills in the session id), on the
/// site at `base` (see `Stripe::return_base_url`).
pub fn success_url(base: &str) -> String {
    format!("{}/order-complete?session_id={{CHECKOUT_SESSION_ID}}", base.trim_end_matches('/'))
}

/// The public view of a print: no Stripe ids, plus a summary of its painting.
pub fn public_print(print: &Value, painting: &Value) -> Value {
    let mut out = print.clone();
    if let Some(map) = out.as_object_mut() {
        map.remove("stripe");
        let sold_out = print["soldOut"].as_bool().unwrap_or(false);
        map.insert("soldOut".into(), json!(sold_out));
        map.insert("comingSoon".into(), json!(is_coming_soon(print)));
        let live = is_live(print);
        // The print page's Purchase button (POST /api/v1/checkout/...) needs this.
        map.insert("purchasable".into(), json!(live));
        match print["stripe"]["paymentLinkUrl"].as_str().filter(|_| live) {
            Some(url) => map.insert("buyUrl".into(), json!(url)),
            None => map.remove("buyUrl"),
        };
        let painting_title = painting["title"].as_str().unwrap_or_default();
        map.insert("name".into(), json!(display_name(print, painting_title)));
        map.insert("sizeLabel".into(), json!(size_label(&print["size"])));
        map.insert(
            "artwork".into(),
            json!({
                "slug": painting["slug"],
                "title": painting["title"],
                "image": painting["images"].get(0).cloned().unwrap_or(Value::Null),
            }),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://api.example.com";

    fn input() -> PrintInput {
        serde_json::from_value(json!({
            "painting": "mount-pleasant",
            "title": " Archival Limited Edition ",
            "size": { "width": 24, "height": 36 },
            "editionSize": 15,
            "priceCents": 18000
        }))
        .unwrap()
    }

    #[test]
    fn builds_a_print_and_names_it() {
        let doc = build_print("mp-archival", &input(), None, BASE).unwrap();
        assert_eq!(doc["title"], "Archival Limited Edition");
        assert_eq!(doc["editionSize"], 15);
        assert_eq!(doc["forSale"], true);
        assert!(doc.get("dropDescription").is_none(), "none given");
        let mut timed = input();
        timed.coming_soon = true;
        timed.release_at = Some("2026-12-08T09:00:00-08:00".into());
        assert_eq!(build_print("mp-archival", &timed, None, BASE).unwrap()["releaseAt"], "2026-12-08T17:00:00Z", "stored in UTC");
        timed.coming_soon = false;
        assert!(build_print("mp-archival", &timed, None, BASE).unwrap().get("releaseAt").is_none(), "only while coming soon");
        timed.coming_soon = true;
        timed.release_at = Some("next tuesday".into());
        assert!(build_print("mp-archival", &timed, None, BASE).is_err());
        let mut with_drop = input();
        with_drop.drop_description = " Only available June 1 to 14. ".into();
        let doc = build_print("mp-archival", &with_drop, Some(&doc), BASE).unwrap();
        assert_eq!(doc["dropDescription"], "Only available June 1 to 14.");
        let doc = build_print("mp-archival", &input(), Some(&doc), BASE).unwrap();
        assert!(doc.get("dropDescription").is_none(), "cleared");
        assert_eq!(display_name(&doc, "Mount Pleasant"), "Mount Pleasant | Archival Limited Edition 24 x 36");
        assert_eq!(size_label(&json!({ "width": 8.5, "height": 11 })), "8.5 x 11");
    }

    #[test]
    fn rejects_bad_prints() {
        let mut no_title = input();
        no_title.title = " ".into();
        let mut free = input();
        free.price_cents = 0;
        let mut huge_edition = input();
        huge_edition.edition_size = Some(0);
        let mut tiny = input();
        tiny.size.width = 0.0;
        for bad in [no_title, free, huge_edition, tiny] {
            assert!(build_print("x", &bad, None, BASE).is_err());
        }
    }

    #[test]
    fn keeps_stripe_state_when_edited() {
        let existing = json!({ "stripe": { "productId": "prod_1", "active": true } });
        let doc = build_print("x", &input(), Some(&existing), BASE).unwrap();
        assert_eq!(doc["stripe"]["productId"], "prod_1");
    }

    #[test]
    fn public_view_hides_stripe_ids_and_only_offers_live_links() {
        let painting = json!({ "slug": "mount-pleasant", "title": "Mount Pleasant", "images": [{ "url": "/mp.jpg" }] });
        let mut print = build_print("x", &input(), None, BASE).unwrap();
        print["stripe"] = json!({ "productId": "prod_1", "paymentLinkUrl": "https://buy.stripe.com/x", "active": true });
        let public = public_print(&print, &painting);
        assert!(public.get("stripe").is_none());
        assert_eq!(public["buyUrl"], "https://buy.stripe.com/x");
        assert_eq!(public["artwork"]["image"]["url"], "/mp.jpg");
        assert_eq!(public["sizeLabel"], "24 x 36");

        print["forSale"] = json!(false);
        assert!(public_print(&print, &painting).get("buyUrl").is_none());
    }

    #[actix_web::test]
    async fn test_mode_sync_records_a_link_and_takes_it_down() {
        use crate::config::StripeSettings;
        use crate::content::TenantId;
        let stripe = super::super::stripe::Stripe::new(&StripeSettings { offline: true, ..Default::default() });
        let tenant = TenantId::parse("acme").unwrap();
        let account = stripe.account(&tenant).unwrap();
        let countries = vec!["CA".to_string()];
        let wanted = Wanted {
            name: "MP | A 8 x 10", image: None, price_cents: 3000, currency: "cad", limit: Some(15),
            shipping_countries: &countries, shipping_rates: &[], success_url: None, tenant: "acme", slug: "x",
        };
        let mut state = PrintStripe::default();
        sync(&account, &mut state, Some(&wanted)).await.unwrap();
        assert!(state.active && state.product_id.is_some() && state.payment_link_id.is_some());
        let first_link = state.payment_link_id.clone();

        // A new price means a new payment link.
        let dearer = Wanted { price_cents: 4000, ..wanted };
        sync(&account, &mut state, Some(&dearer)).await.unwrap();
        assert_ne!(state.payment_link_id, first_link);
        assert_eq!(state.price_cents, Some(4000));

        // A new shipping rate means a new payment link too.
        let before = state.payment_link_id.clone();
        let rates = vec!["shr_1".to_string(), "shr_2".to_string()];
        let shipped = Wanted { shipping_rates: &rates, ..dearer };
        sync(&account, &mut state, Some(&shipped)).await.unwrap();
        assert_ne!(state.payment_link_id, before);
        assert_eq!(state.link_shipping_rates, rates);

        sync(&account, &mut state, None).await.unwrap();
        assert!(!state.active);
    }

    #[test]
    fn sold_out_prints_offer_no_buy_link() {
        let painting = json!({ "slug": "mp", "title": "MP", "images": [] });
        let mut print = build_print("x", &input(), None, BASE).unwrap();
        print["stripe"] = json!({ "paymentLinkUrl": "https://buy.stripe.com/x", "active": true });
        print["soldOut"] = json!(true);
        let public = public_print(&print, &painting);
        assert_eq!(public["soldOut"], true);
        assert!(public.get("buyUrl").is_none());
    }

    #[test]
    fn coming_soon_prints_are_shown_without_a_buy_link() {
        let painting = json!({ "slug": "mp", "title": "MP", "images": [] });
        let mut soon = input();
        soon.coming_soon = true;
        let mut print = build_print("x", &soon, None, BASE).unwrap();
        assert_eq!(print["comingSoon"], true);
        print["stripe"] = json!({ "paymentLinkUrl": "https://buy.stripe.com/x", "active": true });
        let public = public_print(&print, &painting);
        assert_eq!(public["comingSoon"], true);
        assert_eq!(public["purchasable"], false);
        assert!(public.get("buyUrl").is_none());

        // Switched off: the drop is live.
        let live = build_print("x", &input(), Some(&print), BASE).unwrap();
        assert_eq!(live["comingSoon"], false);
        assert_eq!(public_print(&live, &painting)["buyUrl"], "https://buy.stripe.com/x");
    }

    #[test]
    fn quantity_is_capped_by_copies_left() {
        let limited = json!({ "editionSize": 15 });
        assert_eq!(max_quantity(&limited, 0), MAX_QUANTITY);
        assert_eq!(max_quantity(&limited, 12), 3);
        assert_eq!(max_quantity(&limited, 15), 0);
        assert_eq!(max_quantity(&json!({}), 500), MAX_QUANTITY);
    }

    #[test]
    fn size_options_list_the_paintings_prints_smallest_first() {
        let print = |slug: &str, painting: &str, w: f64, h: f64, for_sale: bool| {
            json!({ "slug": slug, "painting": painting, "size": { "width": w, "height": h }, "priceCents": 100, "forSale": for_sale })
        };
        let mut big = print("big", "mp", 24.0, 36.0, true);
        big["editionSize"] = json!(15);
        let prints = [
            big,
            print("small", "mp", 8.0, 10.0, true),
            print("medium", "mp", 12.0, 16.0, true),
            print("hidden", "mp", 12.0, 16.0, false),
            print("other", "girl", 5.0, 5.0, true),
        ];
        let options = size_options("mp", None, prints.iter());
        let slugs: Vec<&str> = options.iter().map(|o| o["slug"].as_str().unwrap()).collect();
        assert_eq!(slugs, ["big", "small", "medium"], "limited editions first, then smallest first");
        assert_eq!(options[0]["editionSize"], 15);
        assert_eq!(options[1]["sizeLabel"], "8 x 10");
        assert!(options[1].get("editionSize").is_none(), "open edition");

        let options = size_options("mp", Some("medium"), prints.iter());
        let slugs: Vec<&str> = options.iter().map(|o| o["slug"].as_str().unwrap()).collect();
        assert_eq!(slugs, ["medium", "big", "small"], "the default print first");
    }

    #[test]
    fn shipping_options_carry_their_descriptions() {
        let rate = json!({ "rateId": "shr_1", "label": "Local pickup", "amountCents": 0, "currency": "cad" });
        let site = json!({ "store": { "shippingOptions": [
            { "label": "Local pickup", "amountCents": 0, "description": "From the studio.", "stripe": rate },
            { "label": "Canadian shipping", "amountCents": 2000 },
        ] } });
        let summary = shipping_summary(&site);
        assert_eq!(summary[0]["description"], "From the studio.");
        assert!(summary[0].get("stripe").is_none());
        assert!(summary[1].get("description").is_none());
        assert_eq!(shipping_option(&site, "shr_1").and_then(|o| o.description).as_deref(), Some("From the studio."));

        // Saved without a description, there's no empty field in the site document.
        let plain = Shipping { label: "Canadian shipping".into(), amount_cents: 2000, ..Default::default() };
        assert!(serde_json::to_value(&plain).unwrap().get("description").is_none());
    }

    #[test]
    fn success_url_points_at_the_sites_thank_you_page() {
        assert_eq!(success_url("https://siansahil.com/"), "https://siansahil.com/order-complete?session_id={CHECKOUT_SESSION_ID}");
    }

    #[test]
    fn buyers_return_to_the_site_or_to_the_local_one() {
        use crate::config::StripeSettings;
        let site = json!({ "url": "https://siansahil.com/" });
        assert_eq!(super::super::stripe::Stripe::new(&StripeSettings::default()).return_base_url(&site).as_deref(), Some("https://siansahil.com"));
        assert_eq!(super::super::stripe::Stripe::new(&StripeSettings::default()).return_base_url(&json!({})), None);
        let local = StripeSettings { return_base_url: Some("http://localhost:3000/".into()), ..Default::default() };
        assert_eq!(super::super::stripe::Stripe::new(&local).return_base_url(&site).as_deref(), Some("http://localhost:3000"));
    }
}
