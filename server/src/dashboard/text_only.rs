//! "Text only" edits: what a dashboard user may change in a site, page, form or
//! collection document.
//!
//! The new document must have exactly the same shape as the stored one: the same
//! fields, the same list lengths and the same numbers/booleans. Only text values
//! may differ, and not the ones that control layout, links or wiring (block types,
//! link targets, image URLs, form ids, theme colours, ...). So the dashboard can
//! reword anything a visitor reads, but can't restructure the site.
//!
//! One exception: a FAQ block's questions are the artist's to organise. Its
//! categories (each a title and a list of questions) can be added, renamed,
//! reordered and removed, and so can the questions in them, as long as every entry
//! is just a question and an answer. A FAQ still in the older shape (one plain
//! `items` list) can be edited as is, or turned into categories.
//!
//! The dashboard UI hides the locked fields; this check is what actually enforces it.

use serde_json::Value;

/// Text fields that are wiring, not wording. Locked wherever they appear.
pub const LOCKED_KEYS: &[&str] = &[
    "$type",
    "slug",
    "type",
    "id",
    "url",
    "to",
    "href",
    "formId",
    "defaultCollection",
    "fieldType",
    "variant",
    "imagePosition",
    "locale",
    "currency",
    "robots",
    "category",
    "sort",
    "status",
    "shopifyHandle",
    "subscriptionHandle",
    "printClubHandle",
    "titleTemplate",
];

/// Whole sections that are configuration. Everything inside them is locked.
pub const LOCKED_SECTIONS: &[&str] =
    &["theme", "favicons", "integrations", "filter", "search", "fonts", "views", "store"];

/// Longest text value accepted.
pub const MAX_TEXT_CHARS: usize = 50_000;

/// Most questions one FAQ block can hold (across all its categories).
pub const MAX_FAQ_ITEMS: usize = 200;

/// Most categories one FAQ block can hold.
pub const MAX_FAQ_CATEGORIES: usize = 30;

/// Longest category title.
pub const MAX_FAQ_CATEGORY_CHARS: usize = 80;

/// A FAQ block's question lists: the categories, or the older single list.
const FAQ_LISTS: &[&str] = &["categories", "items"];

/// `Ok(())` when `new` differs from `old` only in unlocked text values.
pub fn check_text_only(old: &Value, new: &Value) -> Result<(), String> {
    walk(old, new, "", false)
}

fn walk(old: &Value, new: &Value, path: &str, locked: bool) -> Result<(), String> {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) if !locked && a.get("type").and_then(Value::as_str) == Some("faq") => {
            walk_faq_block(a, b, path)
        }
        (Value::Object(a), Value::Object(b)) => {
            if a.len() != b.len() || a.keys().any(|k| !b.contains_key(k)) {
                return Err(format!("{}: fields can't be added or removed here.", label(path)));
            }
            for (key, a_value) in a {
                let child_locked = locked || LOCKED_KEYS.contains(&key.as_str()) || LOCKED_SECTIONS.contains(&key.as_str());
                walk(a_value, &b[key], &join(path, key), child_locked)?;
            }
            Ok(())
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                return Err(format!("{}: items can't be added or removed here.", label(path)));
            }
            for (i, (a_item, b_item)) in a.iter().zip(b).enumerate() {
                walk(a_item, b_item, &join(path, &i.to_string()), locked)?;
            }
            Ok(())
        }
        (Value::String(a), Value::String(b)) => {
            if a != b && locked {
                return Err(format!("{} can't be changed here.", label(path)));
            }
            if b.chars().count() > MAX_TEXT_CHARS {
                return Err(format!("{} is too long.", label(path)));
            }
            Ok(())
        }
        (a, b) if a == b => Ok(()),
        _ => Err(format!("{} can't be changed here.", label(path))),
    }
}

/// A FAQ block: its question lists are checked for shape (see `check_faq_categories`),
/// everything else in it (its type, ...) follows the usual text-only rules.
fn walk_faq_block(a: &serde_json::Map<String, Value>, b: &serde_json::Map<String, Value>, path: &str) -> Result<(), String> {
    let others = |m: &serde_json::Map<String, Value>| m.keys().filter(|k| !FAQ_LISTS.contains(&k.as_str())).cloned().collect::<Vec<_>>();
    if others(a) != others(b) {
        return Err(format!("{}: fields can't be added or removed here.", label(path)));
    }
    for key in others(a) {
        let locked = LOCKED_KEYS.contains(&key.as_str()) || LOCKED_SECTIONS.contains(&key.as_str());
        walk(&a[&key], &b[&key], &join(path, &key), locked)?;
    }
    match (b.get("categories"), b.get("items")) {
        (Some(categories), None) => check_faq_categories(categories, &join(path, "categories")),
        (None, Some(items)) => check_faq_items(items, &join(path, "items"), None).map(|_| ()),
        _ => Err(format!("{} must have a list of question categories.", label(path))),
    }
}

/// A FAQ's categories: each exactly a title and a list of questions.
fn check_faq_categories(categories: &Value, path: &str) -> Result<(), String> {
    let categories = categories.as_array().ok_or_else(|| format!("{} must be a list of categories.", label(path)))?;
    if categories.len() > MAX_FAQ_CATEGORIES {
        return Err(format!("At most {MAX_FAQ_CATEGORIES} FAQ categories."));
    }
    let mut total = 0;
    for (i, category) in categories.iter().enumerate() {
        let here = join(path, &i.to_string());
        let shape_error = || format!("{} must be a category: a title and its questions.", label(&here));
        let fields = category.as_object().filter(|o| o.len() == 2).ok_or_else(shape_error)?;
        let title = fields.get("title").and_then(Value::as_str).ok_or_else(shape_error)?;
        let items = fields.get("items").ok_or_else(shape_error)?;
        if title.trim().is_empty() {
            return Err(format!("Category {} needs a name (or remove it).", i + 1));
        }
        if title.chars().count() > MAX_FAQ_CATEGORY_CHARS {
            return Err(format!("Category \"{}\" has too long a name (at most {MAX_FAQ_CATEGORY_CHARS} characters).", title.trim()));
        }
        total += check_faq_items(items, &join(&here, "items"), Some(title.trim()))?;
    }
    if total > MAX_FAQ_ITEMS {
        return Err(format!("At most {MAX_FAQ_ITEMS} FAQ questions in all."));
    }
    Ok(())
}

/// A list of questions: each exactly a question (not blank) and an answer. Returns how many.
fn check_faq_items(items: &Value, path: &str, category: Option<&str>) -> Result<usize, String> {
    let items = items.as_array().ok_or_else(|| format!("{} must be a list of questions.", label(path)))?;
    if items.len() > MAX_FAQ_ITEMS {
        return Err(format!("At most {MAX_FAQ_ITEMS} FAQ questions in all."));
    }
    let name = |i: usize| match category {
        Some(c) => format!("Question {} in \"{c}\"", i + 1),
        None => format!("Question {}", i + 1),
    };
    for (i, item) in items.iter().enumerate() {
        let shape_error = || format!("{} must be a question and an answer.", name(i));
        let fields = item.as_object().filter(|o| o.len() == 2).ok_or_else(shape_error)?;
        for key in ["question", "answer"] {
            let text = fields.get(key).and_then(Value::as_str).ok_or_else(shape_error)?;
            if text.chars().count() > MAX_TEXT_CHARS {
                return Err(format!("{} is too long.", name(i)));
            }
            if key == "question" && text.trim().is_empty() {
                return Err(format!("{} needs some text (or remove it).", name(i)));
            }
        }
    }
    Ok(items.len())
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_string() } else { format!("{path}.{key}") }
}

fn label(path: &str) -> String {
    if path.is_empty() { "The document".into() } else { format!("'{path}'") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page() -> Value {
        json!({
            "$type": "page",
            "slug": "home",
            "blocks": [{
                "type": "hero",
                "title": "Hello",
                "primary": { "label": "Gallery", "to": "/products", "search": { "collection": "gallery" } },
                "heroImage": { "url": "/a.jpg", "width": 10, "height": 20, "alternativeText": "A" }
            }],
            "theme": { "colors": { "background": "#fff" } }
        })
    }

    fn edit(f: impl FnOnce(&mut Value)) -> Value {
        let mut v = page();
        f(&mut v);
        v
    }

    #[test]
    fn allows_changing_visible_text() {
        let new = edit(|v| {
            v["blocks"][0]["title"] = json!("Welcome");
            v["blocks"][0]["primary"]["label"] = json!("See the gallery");
            v["blocks"][0]["heroImage"]["alternativeText"] = json!("Painting");
        });
        assert!(check_text_only(&page(), &new).is_ok());
        assert!(check_text_only(&page(), &page()).is_ok());
    }

    #[test]
    fn rejects_wiring_layout_and_configuration_changes() {
        let cases: Vec<Box<dyn Fn(&mut Value)>> = vec![
            Box::new(|v| v["blocks"][0]["type"] = json!("faq")),
            Box::new(|v| v["blocks"][0]["primary"]["to"] = json!("https://evil.example")),
            Box::new(|v| v["blocks"][0]["primary"]["search"]["collection"] = json!("other")),
            Box::new(|v| v["blocks"][0]["heroImage"]["url"] = json!("/b.jpg")),
            Box::new(|v| v["blocks"][0]["heroImage"]["width"] = json!(11)),
            Box::new(|v| v["theme"]["colors"]["background"] = json!("#000")),
            Box::new(|v| v["slug"] = json!("other")),
        ];
        for change in cases {
            let new = edit(|v| change(v));
            assert!(check_text_only(&page(), &new).is_err(), "{new}");
        }
    }

    #[test]
    fn rejects_structural_changes() {
        let added_block = edit(|v| v["blocks"].as_array_mut().unwrap().push(json!({ "type": "richText", "body": "x" })));
        let added_field = edit(|v| v["blocks"][0]["subtitle"] = json!("x"));
        let removed_field = edit(|v| {
            v["blocks"][0].as_object_mut().unwrap().remove("title");
        });
        let text_to_number = edit(|v| v["blocks"][0]["title"] = json!(5));
        for new in [added_block, added_field, removed_field, text_to_number] {
            assert!(check_text_only(&page(), &new).is_err(), "{new}");
        }
    }

    fn faq_page() -> Value {
        json!({ "$type": "page", "slug": "faq", "blocks": [{ "type": "faq", "categories": [
            { "title": "Prints", "items": [{ "question": "Q1", "answer": "A1" }, { "question": "Q2", "answer": "A2" }] },
            { "title": "Commissions", "items": [{ "question": "Q3", "answer": "A3" }] }
        ] }] })
    }

    fn faq_edit(f: impl FnOnce(&mut Value)) -> Value {
        let mut v = faq_page();
        f(&mut v["blocks"][0]);
        v
    }

    fn categories(block: &mut Value) -> &mut Vec<Value> {
        block["categories"].as_array_mut().unwrap()
    }

    #[test]
    fn faq_categories_and_questions_can_be_reorganised() {
        let changes: Vec<Box<dyn Fn(&mut Value)>> = vec![
            Box::new(|b| categories(b).push(json!({ "title": "Shipping", "items": [] }))),
            Box::new(|b| { categories(b).remove(0); }),
            Box::new(|b| categories(b).reverse()),
            Box::new(|b| b["categories"][1]["title"] = json!("Commissions & pricing")),
            Box::new(|b| b["categories"][0]["items"].as_array_mut().unwrap().push(json!({ "question": "Q4", "answer": "" }))),
            Box::new(|b| { b["categories"][0]["items"].as_array_mut().unwrap().remove(1); }),
            Box::new(|b| b["categories"] = json!([])),
        ];
        for change in changes {
            let new = faq_edit(|b| change(b));
            assert!(check_text_only(&faq_page(), &new).is_ok(), "{new}");
        }
    }

    #[test]
    fn an_older_single_list_faq_can_be_edited_or_turned_into_categories() {
        let old = json!({ "$type": "page", "slug": "faq", "blocks": [{ "type": "faq", "items": [{ "question": "Q1", "answer": "A1" }] }] });
        let mut grown = old.clone();
        grown["blocks"][0]["items"].as_array_mut().unwrap().push(json!({ "question": "Q2", "answer": "A2" }));
        assert!(check_text_only(&old, &grown).is_ok());
        let converted = json!({ "$type": "page", "slug": "faq", "blocks": [{ "type": "faq", "categories": [
            { "title": "General", "items": [{ "question": "Q1", "answer": "A1" }] }
        ] }] });
        assert!(check_text_only(&old, &converted).is_ok());
    }

    #[test]
    fn faq_entries_must_keep_their_shape() {
        let bad: Vec<Box<dyn Fn(&mut Value)>> = vec![
            // Questions: exactly a (non-blank) question and an answer.
            Box::new(|b| b["categories"][0]["items"].as_array_mut().unwrap().push(json!({ "question": "Q", "answer": "A", "to": "/x" }))),
            Box::new(|b| b["categories"][0]["items"].as_array_mut().unwrap().push(json!({ "question": "Q" }))),
            Box::new(|b| b["categories"][0]["items"].as_array_mut().unwrap().push(json!({ "question": 1, "answer": "A" }))),
            Box::new(|b| b["categories"][0]["items"].as_array_mut().unwrap().push(json!({ "question": "  ", "answer": "A" }))),
            // Categories: exactly a (non-blank) title and a list of questions.
            Box::new(|b| categories(b).push(json!({ "title": "", "items": [] }))),
            Box::new(|b| categories(b).push(json!({ "title": "X" }))),
            Box::new(|b| categories(b).push(json!({ "title": "X", "items": [], "href": "/x" }))),
            Box::new(|b| categories(b).push(json!({ "title": "x".repeat(MAX_FAQ_CATEGORY_CHARS + 1), "items": [] }))),
            Box::new(|b| b["categories"] = json!("x")),
            Box::new(|b| b["categories"] = json!(vec![json!({ "title": "C", "items": [] }); MAX_FAQ_CATEGORIES + 1])),
            Box::new(|b| b["categories"] = json!([{ "title": "C", "items": vec![json!({ "question": "Q", "answer": "A" }); MAX_FAQ_ITEMS + 1] }])),
            // The block itself: still a FAQ, with one list of questions and nothing else added.
            Box::new(|b| b["type"] = json!("richText")),
            Box::new(|b| b["items"] = json!([])),
            Box::new(|b| { b.as_object_mut().unwrap().remove("categories"); }),
            Box::new(|b| b["extra"] = json!("x")),
        ];
        for change in bad {
            let new = faq_edit(|b| change(b));
            assert!(check_text_only(&faq_page(), &new).is_err(), "{new}");
        }
        // Other blocks' lists stay fixed.
        let mut other = page();
        other["blocks"][0]["items"] = json!([]);
        let mut grown = other.clone();
        grown["blocks"][0]["items"] = json!([{ "question": "Q", "answer": "A" }]);
        assert!(check_text_only(&other, &grown).is_err());
    }

    #[test]
    fn rejects_huge_text() {
        let new = edit(|v| v["blocks"][0]["title"] = json!("x".repeat(MAX_TEXT_CHARS + 1)));
        assert!(check_text_only(&page(), &new).is_err());
    }
}
