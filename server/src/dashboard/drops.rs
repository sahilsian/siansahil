//! Print drops: a title (e.g. "2026"), an optional line of text, and the gallery items in
//! it, in order. The website's Drops page shows them on a map (each item's `location`).
//!
//! Stored as a `drop` document:
//!   { "$type": "drop", "slug": "2026", "title": "2026", "description": "...",
//!     "artworks": ["mount-pleasant", ...], "createdAt": "2026-12-05T..." }

use serde_json::{json, Map, Value};

use super::products::text;

/// Most gallery items one drop can hold.
pub const MAX_ARTWORKS: usize = 100;

/// What the dashboard sends for one drop.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DropInput {
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Gallery item slugs, in the order they're listed.
    #[serde(default)]
    pub artworks: Vec<String>,
}

/// Check `input` (`known` = the site's gallery item slugs) and merge it onto `existing`.
pub fn build_drop(slug: &str, input: &DropInput, existing: Option<&Value>, known: &[String], now: &str) -> Result<Value, String> {
    let mut doc: Map<String, Value> = existing.and_then(Value::as_object).cloned().unwrap_or_default();
    doc.insert("$type".into(), json!("drop"));
    doc.insert("slug".into(), json!(slug));
    doc.insert("title".into(), json!(text("Title", &input.title, 1, 100)?));
    let description = text("Description", &input.description, 0, 2_000)?;
    if description.is_empty() {
        doc.remove("description");
    } else {
        doc.insert("description".into(), json!(description));
    }
    if input.artworks.len() > MAX_ARTWORKS {
        return Err(format!("A drop can have at most {MAX_ARTWORKS} pieces."));
    }
    let mut artworks: Vec<String> = Vec::new();
    for slug in &input.artworks {
        let slug = slug.trim();
        if !known.iter().any(|k| k == slug) {
            return Err(format!("There's no gallery item called '{slug}'."));
        }
        if !artworks.iter().any(|a| a == slug) {
            artworks.push(slug.to_string());
        }
    }
    doc.insert("artworks".into(), json!(artworks));
    doc.entry("createdAt").or_insert_with(|| json!(now));
    Ok(Value::Object(doc))
}

/// Newest first, for the website's menu and the dashboard list.
pub fn newest_first(drops: &mut [Value]) {
    drops.sort_by(|a, b| b["createdAt"].as_str().cmp(&a["createdAt"].as_str()).then_with(|| a["slug"].as_str().cmp(&b["slug"].as_str())));
}

/// The website's view of a drop: its pieces (in order, skipping any deleted since) with
/// their photo and map location.
pub fn public_drop(drop: &Value, products: &[Value]) -> Value {
    let artworks: Vec<Value> = drop["artworks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|slug| products.iter().find(|p| p["slug"] == slug))
        .map(|p| {
            let mut out = json!({
                "slug": p["slug"],
                "title": p["title"],
                "image": p["images"].get(0).cloned().unwrap_or(Value::Null),
            });
            if p["location"]["lat"].is_number() && p["location"]["lng"].is_number() {
                out["location"] = p["location"].clone();
            }
            out
        })
        .collect();
    json!({
        "slug": drop["slug"],
        "title": drop["title"],
        "description": drop["description"],
        "artworks": artworks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(artworks: &[&str]) -> DropInput {
        DropInput { title: " 2026 ".into(), description: String::new(), artworks: artworks.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn builds_a_drop_of_known_pieces() {
        let known = vec!["mp".to_string(), "cc".to_string()];
        let doc = build_drop("2026", &input(&["cc", "mp", "cc"]), None, &known, "2026-12-05T00:00:00Z").unwrap();
        assert_eq!(doc["title"], "2026");
        assert_eq!(doc["artworks"], json!(["cc", "mp"]), "in order, once each");
        assert_eq!(doc["createdAt"], "2026-12-05T00:00:00Z");
        let again = build_drop("2026", &input(&["mp"]), Some(&doc), &known, "2027-01-01T00:00:00Z").unwrap();
        assert_eq!(again["createdAt"], "2026-12-05T00:00:00Z", "kept on edit");
        assert!(build_drop("2026", &input(&["nope"]), None, &known, "x").is_err());
        assert!(build_drop("2026", &DropInput { title: " ".into(), ..input(&[]) }, None, &known, "x").is_err());
    }

    #[test]
    fn the_website_gets_photos_and_locations_in_order() {
        let drop = json!({ "slug": "2026", "title": "2026", "artworks": ["b", "gone", "a"] });
        let products = vec![
            json!({ "slug": "a", "title": "A", "images": [{ "url": "/a.jpg" }], "location": { "lat": 49.2, "lng": -123.1 } }),
            json!({ "slug": "b", "title": "B", "images": [] }),
        ];
        let out = public_drop(&drop, &products);
        let slugs: Vec<&str> = out["artworks"].as_array().unwrap().iter().map(|a| a["slug"].as_str().unwrap()).collect();
        assert_eq!(slugs, ["b", "a"]);
        assert_eq!(out["artworks"][1]["location"]["lat"], 49.2);
        assert!(out["artworks"][0].get("location").is_none());
    }
}
