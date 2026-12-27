/// The kinds of document a tenant has (matches the `documents.doc_type` CHECK).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocType {
    Site,
    Page,
    Product,
    Collection,
    Form,
    /// A print for sale, linked to one painting.
    Print,
    /// A print drop: a title and the gallery items in it (the website's Drops page).
    Drop,
    /// Building supplies sold by the unit (e.g. spindles), picked up at the yard.
    Supply,
}

impl DocType {
    /// Parse the singular type name used in URLs and `$type`.
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "site" => Ok(DocType::Site),
            "page" => Ok(DocType::Page),
            "product" => Ok(DocType::Product),
            "collection" => Ok(DocType::Collection),
            "form" => Ok(DocType::Form),
            "print" => Ok(DocType::Print),
            "drop" => Ok(DocType::Drop),
            "supply" => Ok(DocType::Supply),
            other => Err(format!("'{other}' is not a document type (site, page, product, collection, form, print, drop, supply)")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            DocType::Site => "site",
            DocType::Page => "page",
            DocType::Product => "product",
            DocType::Collection => "collection",
            DocType::Form => "form",
            DocType::Print => "print",
            DocType::Drop => "drop",
            DocType::Supply => "supply",
        }
    }

    /// Folder name under `content/tenants/<id>/` (site lives in `site.json`).
    pub fn folder(self) -> Option<&'static str> {
        match self {
            DocType::Site => None,
            DocType::Page => Some("pages"),
            DocType::Product => Some("products"),
            DocType::Collection => Some("collections"),
            DocType::Form => Some("forms"),
            DocType::Print => Some("prints"),
            DocType::Drop => Some("drops"),
            DocType::Supply => Some("supplies"),
        }
    }
}

/// The key of the single site document per tenant.
pub const SITE_KEY: &str = "main";
