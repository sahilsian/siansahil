//! Public, read-only content endpoints for website heads. The tenant is in the URL:
//!   GET /api/v1/content/{tenantId}/site
//!   GET /api/v1/content/{tenantId}/pages/{slug}
//!   GET /api/v1/content/{tenantId}/products/{slug}
//!   GET /api/v1/content/{tenantId}/collections            (summaries: id, title, description)
//!   GET /api/v1/content/{tenantId}/collections/{id}?search=optional
//!   GET /api/v1/content/{tenantId}/forms/{id}
//!   GET /api/v1/content/{tenantId}/prints                 (prints for sale, with their painting)
//!   GET /api/v1/content/{tenantId}/prints/{slug}

use actix_web::http::header;
use actix_web::{web, HttpResponse};
use serde_json::{json, Map, Value};
use sqlx::PgPool;

use crate::content::{
    get_document, list_documents, product_summaries, referenced_documents, tenant_exists, CollectionQuery, DocType,
    DocumentKey, DocumentLookup, TenantId, SITE_KEY,
};
use crate::dashboard::orders::copies_sold;
use crate::dashboard::prints::{
    is_coming_soon, is_limited, max_quantity, print_order_with_default, public_print, shipping_summary, size_label, size_options,
};
use crate::routes::error::ApiError;

/// Short shared caching: heads/CDNs reuse a response for a minute and may
/// serve a stale one for 5 more while refetching. Admin edits show up within ~1 min.
const CACHE_CONTROL: &str = "public, max-age=60, stale-while-revalidate=300";

#[derive(serde::Deserialize)]
pub struct CollectionParams {
    search: Option<String>,
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.route("/{tenant_id}/site", web::get().to(get_site))
        .route("/{tenant_id}/pages/{slug}", web::get().to(get_page))
        .route("/{tenant_id}/products/{slug}", web::get().to(get_product))
        .route("/{tenant_id}/collections", web::get().to(list_collections))
        .route("/{tenant_id}/collections/{id}", web::get().to(get_collection))
        .route("/{tenant_id}/forms/{id}", web::get().to(get_form))
        .route("/{tenant_id}/prints", web::get().to(list_prints))
        .route("/{tenant_id}/prints/{slug}", web::get().to(get_print))
        .route("/{tenant_id}/drops/{slug}", web::get().to(get_drop))
        .route("/{tenant_id}/supplies", web::get().to(list_supplies))
        .route("/{tenant_id}/supplies/{slug}", web::get().to(get_supply));
}

fn parse_tenant(raw: &str) -> Result<TenantId, ApiError> {
    TenantId::parse(raw).map_err(ApiError::BadRequest)
}

fn parse_key(raw: &str) -> Result<DocumentKey, ApiError> {
    DocumentKey::parse(raw).map_err(ApiError::BadRequest)
}

fn ok(body: Value) -> HttpResponse {
    HttpResponse::Ok().insert_header((header::CACHE_CONTROL, CACHE_CONTROL)).json(body)
}

async fn fetch(pool: &PgPool, tenant: &TenantId, doc_type: DocType, key: &str) -> Result<Value, ApiError> {
    match get_document(pool, tenant, doc_type, key).await? {
        DocumentLookup::Found(doc) => Ok(doc),
        DocumentLookup::TenantNotFound => Err(ApiError::TenantNotFound),
        DocumentLookup::DocumentNotFound => Err(ApiError::NotFound(doc_type.as_str(), key.to_string())),
    }
}

#[tracing::instrument(name = "Get site", skip(pool))]
pub async fn get_site(tenant_id: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&tenant_id)?;
    let mut site = fetch(&pool, &tenant, DocType::Site, SITE_KEY).await?;
    // The print drops, newest first, so the website can show a Drops link: [{ slug, title }].
    let mut drops = list_documents(&pool, &tenant, DocType::Drop).await?;
    crate::dashboard::drops::newest_first(&mut drops);
    site["drops"] = Value::Array(drops.iter().map(|d| json!({ "slug": d["slug"], "title": d["title"] })).collect());
    // Whether the site sells prints at all, so the website can show a Prints link.
    site["hasPrints"] = json!(!list_documents(&pool, &tenant, DocType::Print).await?.is_empty());
    Ok(ok(site))
}

/// One print drop with its pieces in order: { slug, title, description?, artworks: [{ slug,
/// title, image, location? }] } (`location` = { lat, lng } for the map).
#[tracing::instrument(name = "Get drop", skip(pool))]
pub async fn get_drop(path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&path.0)?;
    let slug = parse_key(&path.1)?;
    let drop = fetch(&pool, &tenant, DocType::Drop, slug.as_ref()).await?;
    let products = list_documents(&pool, &tenant, DocType::Product).await?;
    Ok(ok(crate::dashboard::drops::public_drop(&drop, &products)))
}

/// The site's supplies on sale (e.g. spindles), without their Stripe ids.
pub async fn list_supplies(tenant_id: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&tenant_id)?;
    let supplies = list_documents(&pool, &tenant, DocType::Supply).await?;
    let public: Vec<Value> = supplies
        .iter()
        .filter(|s| s["active"].as_bool().unwrap_or(false))
        .map(crate::dashboard::supplies::public_supply)
        .collect();
    Ok(ok(Value::Array(public)))
}

/// One supply (even while switched off, so its page can say it isn't available).
pub async fn get_supply(path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&path.0)?;
    let slug = parse_key(&path.1)?;
    let supply = fetch(&pool, &tenant, DocType::Supply, slug.as_ref()).await?;
    Ok(ok(crate::dashboard::supplies::public_supply(&supply)))
}

/// The page, plus any forms/collections its blocks reference under
/// `included: { forms: {id: doc}, collections: {id: doc} }`.
#[tracing::instrument(name = "Get page", skip(pool))]
pub async fn get_page(path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&path.0)?;
    let slug = parse_key(&path.1)?;
    let mut page = fetch(&pool, &tenant, DocType::Page, slug.as_ref()).await?;

    let mut forms = Map::new();
    let mut collections = Map::new();
    for (doc_type, key) in referenced_documents(&page) {
        // A dangling reference shouldn't take the whole page down; skip it.
        if let DocumentLookup::Found(doc) = get_document(&pool, &tenant, doc_type, &key).await? {
            match doc_type {
                DocType::Form => forms.insert(key, doc),
                DocType::Collection => collections.insert(key, doc),
                _ => None,
            };
        } else {
            tracing::warn!(%key, doc_type = doc_type.as_str(), "Page references a missing document");
        }
    }
    page["included"] = json!({ "forms": forms, "collections": collections });

    Ok(ok(page))
}

#[tracing::instrument(name = "Get product", skip(pool))]
pub async fn get_product(path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&path.0)?;
    let slug = parse_key(&path.1)?;
    let mut product = fetch(&pool, &tenant, DocType::Product, slug.as_ref()).await?;
    // Prints of this painting that are for sale, limited editions first:
    // { slug, title, size, sizeLabel, editionSize?, soldOut?, comingSoon? }.
    let mut for_sale: Vec<Value> = list_documents(&pool, &tenant, DocType::Print)
        .await?
        .into_iter()
        .filter(|p| p["painting"] == slug.as_ref() && p["forSale"].as_bool().unwrap_or(false))
        .collect();
    for_sale.sort_by(print_order_with_default(product["defaultPrint"].as_str()));
    // `defaultPrint` (what the Prints button opens) only while that print is on the site.
    if !for_sale.iter().any(|p| p["slug"] == product["defaultPrint"]) {
        if let Some(doc) = product.as_object_mut() {
            doc.remove("defaultPrint");
        }
    }
    let prints: Vec<Value> = for_sale
        .into_iter()
        .map(|p| {
            let mut out = json!({ "slug": p["slug"], "title": p["title"], "size": p["size"], "sizeLabel": size_label(&p["size"]) });
            if let Some(n) = p.get("editionSize") {
                out["editionSize"] = n.clone();
            }
            if p["soldOut"].as_bool().unwrap_or(false) {
                out["soldOut"] = json!(true);
            }
            if is_coming_soon(&p) {
                out["comingSoon"] = json!(true);
            }
            out
        })
        .collect();
    product["prints"] = Value::Array(prints);
    // The newest print drop this painting is in, if any: { slug, title } (its page names
    // the Prints button after it, e.g. "2026 Drop").
    let mut drops = list_documents(&pool, &tenant, DocType::Drop).await?;
    crate::dashboard::drops::newest_first(&mut drops);
    if let Some(drop) = drops.iter().find(|d| d["artworks"].as_array().is_some_and(|a| a.iter().any(|s| s == slug.as_ref()))) {
        product["drop"] = json!({ "slug": drop["slug"], "title": drop["title"] });
    }
    Ok(ok(product))
}

/// Prints for sale, each with its painting (`artwork: { slug, title, image }`) and
/// display `name`, ordered by painting then price. Prints whose painting is gone are skipped.
#[tracing::instrument(name = "List prints", skip(pool))]
pub async fn list_prints(tenant_id: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&tenant_id)?;
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    let products = list_documents(&pool, &tenant, DocType::Product).await?;
    let mut prints: Vec<Value> = list_documents(&pool, &tenant, DocType::Print)
        .await?
        .iter()
        .filter(|p| p["forSale"].as_bool().unwrap_or(false))
        .filter_map(|p| products.iter().find(|a| a["slug"] == p["painting"]).map(|a| public_print(p, a)))
        .collect();
    // By painting; within a painting, its default print first, then limited editions, then by price.
    let is_default = |p: &Value| {
        products.iter().any(|a| a["slug"] == p["painting"] && a["defaultPrint"].as_str().is_some_and(|d| p["slug"] == d))
    };
    prints.sort_by(|a, b| {
        let key = |p: &Value| {
            (
                p["artwork"]["title"].as_str().unwrap_or_default().to_lowercase(),
                !is_default(p),
                !is_limited(p),
                p["priceCents"].as_i64().unwrap_or_default(),
            )
        };
        key(a).cmp(&key(b))
    });
    Ok(ok(Value::Array(prints)))
}

/// One print (even if no longer for sale: then it has no `buyUrl` and isn't `purchasable`),
/// plus `options` (its painting's prints for sale, by size) and `maxQuantity` (copies
/// one checkout may buy).
#[tracing::instrument(name = "Get print", skip(pool))]
pub async fn get_print(path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&path.0)?;
    let slug = parse_key(&path.1)?;
    let print = fetch(&pool, &tenant, DocType::Print, slug.as_ref()).await?;
    let painting_slug = print["painting"].as_str().unwrap_or_default().to_string();
    let painting = match get_document(&pool, &tenant, DocType::Product, &painting_slug).await? {
        DocumentLookup::Found(doc) => doc,
        _ => return Err(ApiError::NotFound("print", slug.as_ref().to_string())),
    };
    let mut public = public_print(&print, &painting);
    let siblings = list_documents(&pool, &tenant, DocType::Print).await?;
    public["options"] = json!(size_options(&painting_slug, painting["defaultPrint"].as_str(), siblings.iter()));
    let sold = copies_sold(pool.get_ref(), &tenant, slug.as_ref()).await?;
    public["maxQuantity"] = json!(max_quantity(&print, sold));
    // The shipping options buyers choose from at checkout, with their descriptions.
    public["shipping"] = match get_document(&pool, &tenant, DocType::Site, SITE_KEY).await? {
        DocumentLookup::Found(site) => json!(shipping_summary(&site)),
        _ => json!([]),
    };
    Ok(ok(public))
}

/// Every collection as `[{ id, title, description }]`, ordered by id (for filter dropdowns).
#[tracing::instrument(name = "List collections", skip(pool))]
pub async fn list_collections(tenant_id: web::Path<String>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&tenant_id)?;
    if !tenant_exists(&pool, &tenant).await? {
        return Err(ApiError::TenantNotFound);
    }
    let summaries: Vec<Value> = list_documents(&pool, &tenant, DocType::Collection)
        .await?
        .iter()
        .map(|c| json!({ "id": c["id"], "title": c["title"], "description": c["description"] }))
        .collect();
    Ok(ok(Value::Array(summaries)))
}

/// The collection document plus `products`: summaries of matching products.
#[tracing::instrument(name = "Get collection", skip(pool, params))]
pub async fn get_collection(
    path: web::Path<(String, String)>,
    params: web::Query<CollectionParams>,
    pool: web::Data<PgPool>,
) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&path.0)?;
    let id = parse_key(&path.1)?;
    let mut collection = fetch(&pool, &tenant, DocType::Collection, id.as_ref()).await?;
    let products = list_documents(&pool, &tenant, DocType::Product).await?;
    // Artworks whose Prints button is switched off in the dashboard.
    let hidden: std::collections::HashSet<String> = products
        .iter()
        .filter(|p| p["hidePrintsButton"].as_bool().unwrap_or(false))
        .filter_map(|p| p["slug"].as_str().map(str::to_string))
        .collect();
    let defaults: std::collections::HashMap<String, String> = products
        .iter()
        .filter_map(|p| Some((p["slug"].as_str()?.to_string(), p["defaultPrint"].as_str()?.to_string())))
        .collect();

    let query = CollectionQuery { search: params.search.as_deref() };
    let mut summaries = product_summaries(&collection, products, &query);
    // Cards show a "Prints available" button for paintings with a print buyers can get
    // now; `printSlug` is where the button goes: the default print if it can be bought, else
    // the first such print. `printPageSlug` is the print the Prints page's card opens, for
    // every painting with a print on show: one on sale, else coming soon, else sold out.
    // `printFromCents` / `printCurrency`: its lowest print price, for "From $40".
    let prints = list_documents(&pool, &tenant, DocType::Print).await?;
    for summary in &mut summaries {
        let slug = summary["slug"].as_str().unwrap_or_default().to_string();
        let options = size_options(&slug, defaults.get(&slug).map(String::as_str), prints.iter());
        let flag = |o: &Value, key: &str| o[key].as_bool().unwrap_or(false);
        let first = options.iter().find(|o| !flag(o, "soldOut") && !flag(o, "comingSoon")).filter(|_| !hidden.contains(&slug));
        let page = first
            .or_else(|| options.iter().find(|o| !flag(o, "soldOut")))
            .or_else(|| options.first())
            .filter(|_| !hidden.contains(&slug));
        if let Some(page) = page {
            summary["printPageSlug"] = page["slug"].clone();
        }
        // "From $40": the lowest price among its prints that can still be had (on sale or
        // coming soon), else among all of them.
        if !hidden.contains(&slug) {
            let price = |o: &&Value| o["priceCents"].as_i64();
            let cheapest = options
                .iter()
                .filter(|o| !flag(o, "soldOut"))
                .filter(|o| price(o).is_some())
                .min_by_key(|o| price(o))
                .or_else(|| options.iter().filter(|o| price(o).is_some()).min_by_key(|o| price(o)));
            if let Some(cheapest) = cheapest {
                summary["printFromCents"] = cheapest["priceCents"].clone();
                summary["printCurrency"] = cheapest["currency"].clone();
            }
        }
        summary["printsAvailable"] = json!(first.is_some());
        if let Some(first) = first {
            summary["printSlug"] = first["slug"].clone();
        }
    }
    collection["products"] = Value::Array(summaries);
    Ok(ok(collection))
}

#[tracing::instrument(name = "Get form", skip(pool))]
pub async fn get_form(path: web::Path<(String, String)>, pool: web::Data<PgPool>) -> Result<HttpResponse, ApiError> {
    let tenant = parse_tenant(&path.0)?;
    let id = parse_key(&path.1)?;
    Ok(ok(fetch(&pool, &tenant, DocType::Form, id.as_ref()).await?))
}
