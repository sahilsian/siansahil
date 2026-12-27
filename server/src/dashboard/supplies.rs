//! Supplies: building materials sold by the unit (e.g. railing spindles) at one flat price,
//! paid online and picked up at the supplier's yard. Stored as `supply` documents:
//!
//! ```json
//! { "$type": "supply", "slug": "spindle", "name": "Railing spindle", "description": "…",
//!   "images": [Image], "specs": [{ "label": "Height", "value": "36 in" }],
//!   "unit": "spindle", "priceCents": 1199, "currency": "cad", "maxQuantity": 1000,
//!   "pickupAddress": "7047 149 St, Surrey, BC", "active": true,
//!   "stripe": { "productId": "prod_…", "priceId": "price_…" } }
//! ```
//!
//! Each is a Stripe product with one price, tax added on top at checkout (Stripe Tax).

use serde_json::{json, Map, Value};

use super::products::{image, ImageInput};
use super::store::validate_price;
use super::stripe::{StripeAccount, StripeError};

/// Most of one item in a single order, unless the supply sets its own limit.
pub const DEFAULT_MAX_QUANTITY: u32 = 1000;
pub const MAX_SPECS: usize = 20;

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecInput {
    pub label: String,
    pub value: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SupplyInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub images: Vec<ImageInput>,
    #[serde(default)]
    pub specs: Vec<SpecInput>,
    /// What one is called, e.g. "spindle" ("$11.99 per spindle").
    #[serde(default)]
    pub unit: String,
    pub price_cents: i64,
    #[serde(default)]
    pub max_quantity: Option<u32>,
    pub pickup_address: String,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

fn text(field: &str, value: &str, min: usize, max: usize) -> Result<String, String> {
    let v = value.trim();
    let n = v.chars().count();
    if n < min || n > max {
        return Err(if min > 0 && n == 0 { format!("{field} is required.") } else { format!("{field} must be at most {max} characters.") });
    }
    Ok(v.to_string())
}

/// Validate `input` and merge it onto `existing` (or a new document). Stripe state is kept.
pub fn build_supply(slug: &str, input: &SupplyInput, existing: Option<&Value>, currency: &str, media_base: &str) -> Result<Value, String> {
    let mut doc: Map<String, Value> = existing.and_then(Value::as_object).cloned().unwrap_or_default();
    doc.insert("$type".into(), json!("supply"));
    doc.insert("slug".into(), json!(slug));
    doc.insert("name".into(), json!(text("Name", &input.name, 1, 200)?));
    doc.insert("description".into(), json!(text("Description", &input.description, 0, 5000)?));
    let images = input.images.iter().map(|i| image(i, media_base)).collect::<Result<Vec<_>, _>>()?;
    if images.len() > 20 {
        return Err("At most 20 photos.".into());
    }
    doc.insert("images".into(), Value::Array(images));
    if input.specs.len() > MAX_SPECS {
        return Err(format!("At most {MAX_SPECS} specifications."));
    }
    let specs = input
        .specs
        .iter()
        .filter(|s| !s.label.trim().is_empty() || !s.value.trim().is_empty())
        .map(|s| Ok(json!({ "label": text("A specification's name", &s.label, 1, 60)?, "value": text("A specification's value", &s.value, 1, 200)? })))
        .collect::<Result<Vec<_>, String>>()?;
    doc.insert("specs".into(), Value::Array(specs));
    let unit = text("Unit", &input.unit, 0, 40)?;
    doc.insert("unit".into(), json!(if unit.is_empty() { "unit".to_string() } else { unit }));
    doc.insert("priceCents".into(), json!(validate_price("The price", input.price_cents)?));
    doc.insert("currency".into(), json!(currency.to_lowercase()));
    let max = input.max_quantity.unwrap_or(DEFAULT_MAX_QUANTITY);
    if !(1..=100_000).contains(&max) {
        return Err("The most per order must be between 1 and 100,000.".into());
    }
    doc.insert("maxQuantity".into(), json!(max));
    doc.insert("pickupAddress".into(), json!(text("Pickup address", &input.pickup_address, 1, 300)?));
    doc.insert("active".into(), json!(input.active));
    Ok(Value::Object(doc))
}

/// The supply's Stripe product and price.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplyStripe {
    #[serde(default)]
    pub product_id: Option<String>,
    #[serde(default)]
    pub price_id: Option<String>,
    /// The price (cents) and name Stripe has, to know when they need changing.
    #[serde(default)]
    pub price_cents: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
}

impl SupplyStripe {
    pub fn from_supply(doc: &Value) -> Self {
        serde_json::from_value(doc["stripe"].clone()).unwrap_or_default()
    }
}

/// Make Stripe match the document: a product (taxed on top) with the current price and name,
/// archived while the supply is switched off. Returns the Stripe state to save.
pub async fn sync(stripe: &StripeAccount<'_>, doc: &Value, tenant: &str, image: Option<&str>) -> Result<SupplyStripe, (SupplyStripe, StripeError)> {
    let mut state = SupplyStripe::from_supply(doc);
    if state.product_id.as_deref().is_some_and(|id| stripe.is_stale_id(id)) {
        state = SupplyStripe::default();
    }
    let name = doc["name"].as_str().unwrap_or("Item").to_string();
    let cents = doc["priceCents"].as_i64().unwrap_or(0);
    let currency = doc["currency"].as_str().unwrap_or("cad").to_string();
    let active = doc["active"].as_bool().unwrap_or(true);
    let slug = doc["slug"].as_str().unwrap_or_default().to_string();

    let Some(product) = state.product_id.clone() else {
        let meta = [("tenant", tenant), ("supply", slug.as_str())];
        let (product, price) = stripe.create_product_taxed(&name, image, &meta, &currency, cents).await.map_err(|e| (state.clone(), e))?;
        state = SupplyStripe { product_id: Some(product.clone()), price_id: Some(price), price_cents: Some(cents), name: Some(name) };
        if !active {
            stripe.set_product_active(&product, false).await.map_err(|e| (state.clone(), e))?;
        }
        return Ok(state);
    };
    stripe.set_product_active(&product, active).await.map_err(|e| (state.clone(), e))?;
    if state.name.as_deref() != Some(name.as_str()) {
        stripe.rename_product(&product, &name).await.map_err(|e| (state.clone(), e))?;
        state.name = Some(name);
    }
    if state.price_cents != Some(cents) || state.price_id.is_none() {
        let price = stripe.change_price_taxed(&product, state.price_id.as_deref(), &currency, cents).await.map_err(|e| (state.clone(), e))?;
        state.price_id = Some(price);
        state.price_cents = Some(cents);
    }
    Ok(state)
}

/// What the website gets: everything but the Stripe ids.
pub fn public_supply(doc: &Value) -> Value {
    let mut out = doc.clone();
    if let Some(fields) = out.as_object_mut() {
        fields.remove("stripe");
    }
    out
}

/// "Railing spindle × 120"
pub fn order_name(doc: &Value) -> String {
    doc["name"].as_str().unwrap_or("Supply").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> SupplyInput {
        serde_json::from_value(json!({
            "name": " Railing spindle ", "description": "Primed pine.", "unit": "spindle", "priceCents": 1199,
            "specs": [{ "label": "Height", "value": "36 in" }, { "label": " ", "value": "" }],
            "pickupAddress": "7047 149 St, Surrey, BC"
        }))
        .unwrap()
    }

    #[test]
    fn builds_a_supply() {
        let doc = build_supply("spindle", &input(), None, "CAD", "https://api.example.com").unwrap();
        assert_eq!(doc["name"], "Railing spindle");
        assert_eq!(doc["priceCents"], 1199);
        assert_eq!(doc["currency"], "cad");
        assert_eq!(doc["specs"].as_array().unwrap().len(), 1, "blank rows dropped");
        assert_eq!(doc["maxQuantity"], DEFAULT_MAX_QUANTITY);
        assert_eq!(doc["active"], true);
    }

    #[test]
    fn refuses_bad_input() {
        let mut free = input();
        free.price_cents = 0;
        assert!(build_supply("s", &free, None, "cad", "").is_err());
        let mut nowhere = input();
        nowhere.pickup_address = " ".into();
        assert!(build_supply("s", &nowhere, None, "cad", "").is_err());
        let mut zero = input();
        zero.max_quantity = Some(0);
        assert!(build_supply("s", &zero, None, "cad", "").is_err());
    }

    #[test]
    fn the_website_never_sees_stripe_ids() {
        let doc = json!({ "slug": "s", "stripe": { "productId": "prod_1" } });
        assert!(public_supply(&doc).get("stripe").is_none());
    }
}
