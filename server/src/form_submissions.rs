//! Messages from the websites' forms (contact, commission, inquiries): checked, then
//! stored for the dashboard's Messages page. Files sent with them are kept in
//! `form_attachments` and only served to the site's signed-in dashboard users.

use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::content::TenantId;

/// Most file bytes one message may carry (all files together).
pub const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;
/// Largest request body: the files base64-encoded (4/3 larger), plus room for the text.
pub const MAX_BODY_BYTES: usize = MAX_ATTACHMENT_BYTES / 3 * 4 + 1024 * 1024;
const MAX_FIELDS: usize = 100;
const MAX_FILES: usize = 20;
const MAX_TEXT: usize = 20_000;

/// What the websites send (the same shape their forms have always built).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    pub form_id: String,
    #[serde(default)]
    pub form_title: Option<String>,
    pub payload: Payload,
    #[serde(default)]
    pub metadata: Metadata,
}

#[derive(Debug, Deserialize)]
pub struct Payload {
    pub fields: Vec<Field>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    #[serde(default)]
    pub field_id: String,
    pub field_name: String,
    #[serde(default)]
    pub field_type: String,
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    #[serde(default)]
    pub referrer: Option<String>,
}

pub struct NewAttachment {
    pub id: Uuid,
    pub filename: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// A checked message, ready to store.
pub struct Message {
    pub form_id: String,
    pub form_title: String,
    pub name: Option<String>,
    pub email: Option<String>,
    /// `[{ name, section?, value, attachments? }]`
    pub fields: Value,
    pub page_url: Option<String>,
    pub attachments: Vec<NewAttachment>,
}

fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

fn non_empty(s: String) -> Option<String> {
    (!s.is_empty()).then_some(s)
}

fn looks_like_email(s: &str) -> bool {
    let s = s.trim();
    let Some((local, domain)) = s.split_once('@') else { return false };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !s.contains(char::is_whitespace)
}

/// A filename safe to show and offer for download: no folders or control characters.
fn clean_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = base.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '<' | '>')).take(200).collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() || cleaned.chars().all(|c| c == '.') { "file".into() } else { cleaned }
}

/// "image/jpeg"-style types only; anything else is stored as a generic download.
fn clean_content_type(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    let ok = t.split_once('/').is_some_and(|(a, b)| {
        let part = |s: &str| !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
        part(a) && part(b)
    });
    if ok { t } else { "application/octet-stream".into() }
}

/// Check and tidy what a website sent.
pub fn check(submission: Submission) -> Result<Message, String> {
    let form_id = clip(&submission.form_id, 100);
    if form_id.is_empty() {
        return Err("The form is missing its id.".into());
    }
    if submission.payload.fields.is_empty() {
        return Err("The form is empty.".into());
    }
    if submission.payload.fields.len() > MAX_FIELDS {
        return Err("The form has too many fields.".into());
    }
    let form_title = submission.form_title.as_deref().map(|t| clip(t, 200)).and_then(non_empty).unwrap_or_else(|| form_id.clone());

    let mut fields = Vec::new();
    let mut attachments = Vec::new();
    let mut attachment_bytes = 0usize;
    let mut name = None;
    let mut email = None;
    for field in submission.payload.fields {
        let label = non_empty(clip(&field.field_name, 200)).unwrap_or_else(|| clip(&field.field_id, 200));
        let mut out = json!({ "name": label });
        if let Some(section) = field.section.as_deref().map(|s| clip(s, 200)).and_then(non_empty) {
            out["section"] = json!(section);
        }
        let value = match &field.value {
            Value::String(s) => clip(s, MAX_TEXT),
            Value::Bool(b) => (if *b { "Yes" } else { "No" }).to_string(),
            Value::Number(n) => n.to_string(),
            Value::Array(items) if items.iter().all(Value::is_object) && !items.is_empty() => {
                let mut files = Vec::new();
                for item in items {
                    if attachments.len() >= MAX_FILES {
                        return Err(format!("At most {MAX_FILES} files can be sent."));
                    }
                    let content = item["content"].as_str().unwrap_or_default();
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(content.trim())
                        .map_err(|_| "A file couldn't be read. Please try attaching it again.".to_string())?;
                    attachment_bytes += bytes.len();
                    if attachment_bytes > MAX_ATTACHMENT_BYTES {
                        return Err(format!("The files are too large (at most {} MB in total).", MAX_ATTACHMENT_BYTES / 1024 / 1024));
                    }
                    let attachment = NewAttachment {
                        id: Uuid::new_v4(),
                        filename: clean_filename(item["filename"].as_str().unwrap_or_default()),
                        content_type: clean_content_type(item["contentType"].as_str().unwrap_or_default()),
                        bytes,
                    };
                    files.push(json!({
                        "id": attachment.id,
                        "filename": attachment.filename,
                        "contentType": attachment.content_type,
                        "sizeBytes": attachment.bytes.len(),
                    }));
                    attachments.push(attachment);
                }
                out["attachments"] = Value::Array(files);
                String::new()
            }
            Value::Array(items) => clip(&items.iter().filter_map(Value::as_str).map(str::trim).collect::<Vec<_>>().join(", "), MAX_TEXT),
            _ => String::new(),
        };
        if email.is_none() && (field.field_type == "email" || field.field_id == "email") && looks_like_email(&value) {
            email = Some(value.trim().to_string());
        }
        if name.is_none() && !value.is_empty() && (field.field_id == "name" || label.eq_ignore_ascii_case("name")) {
            name = Some(clip(&value, 200));
        }
        out["value"] = json!(value);
        fields.push(out);
    }

    let page_url = submission
        .metadata
        .referrer
        .as_deref()
        .map(|r| clip(r, 2000))
        .filter(|r| r.starts_with("https://") || r.starts_with("http://"));
    Ok(Message { form_id, form_title, name, email, fields: Value::Array(fields), page_url, attachments })
}

/// Store a message and its files. Returns its id.
pub async fn save(pool: &PgPool, tenant: &TenantId, message: &Message) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::new_v4();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO form_submissions (id, tenant_id, form_id, form_title, name, email, fields, page_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(tenant.as_ref())
    .bind(&message.form_id)
    .bind(&message.form_title)
    .bind(&message.name)
    .bind(&message.email)
    .bind(&message.fields)
    .bind(&message.page_url)
    .execute(&mut *tx)
    .await?;
    for file in &message.attachments {
        sqlx::query(
            "INSERT INTO form_attachments (id, submission_id, filename, content_type, size_bytes, bytes) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(file.id)
        .bind(id)
        .bind(&file.filename)
        .bind(&file.content_type)
        .bind(file.bytes.len() as i32)
        .bind(&file.bytes)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(id)
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    form_id: String,
    form_title: String,
    name: Option<String>,
    email: Option<String>,
    fields: Value,
    page_url: Option<String>,
    read_at: Option<chrono::DateTime<chrono::Utc>>,
    created_at: chrono::DateTime<chrono::Utc>,
}

/// A site's messages, newest first, as the dashboard shows them.
pub async fn list(pool: &PgPool, tenant: &TenantId) -> Result<Vec<Value>, sqlx::Error> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, form_id, form_title, name, email, fields, page_url, read_at, created_at
         FROM form_submissions WHERE tenant_id = $1 ORDER BY created_at DESC LIMIT 1000",
    )
    .bind(tenant.as_ref())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id,
                "formId": r.form_id,
                "formTitle": r.form_title,
                "name": r.name,
                "email": r.email,
                "fields": r.fields,
                "pageUrl": r.page_url,
                "readAt": r.read_at,
                "createdAt": r.created_at,
            })
        })
        .collect())
}

/// Mark a message read (now) or unread. False if it isn't this site's.
pub async fn set_read(pool: &PgPool, tenant: &TenantId, id: Uuid, read: bool) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE form_submissions SET read_at = CASE WHEN $3 THEN COALESCE(read_at, now()) ELSE NULL END
         WHERE tenant_id = $1 AND id = $2",
    )
    .bind(tenant.as_ref())
    .bind(id)
    .bind(read)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Delete a message and its files. False if it isn't this site's.
pub async fn delete(pool: &PgPool, tenant: &TenantId, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM form_submissions WHERE tenant_id = $1 AND id = $2")
        .bind(tenant.as_ref())
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// One file sent with one of this site's messages: (filename, content type, bytes).
pub async fn attachment(
    pool: &PgPool,
    tenant: &TenantId,
    submission: Uuid,
    id: Uuid,
) -> Result<Option<(String, String, Vec<u8>)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT a.filename, a.content_type, a.bytes FROM form_attachments a
         JOIN form_submissions s ON s.id = a.submission_id
         WHERE s.tenant_id = $1 AND s.id = $2 AND a.id = $3",
    )
    .bind(tenant.as_ref())
    .bind(submission)
    .bind(id)
    .fetch_optional(pool)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn submission(fields: Value) -> Submission {
        serde_json::from_value(json!({
            "formId": "commission",
            "formTitle": "Commission",
            "payload": { "fields": fields },
            "metadata": { "userAgent": "x", "submittedAt": "now", "submissionAttempt": 1, "referrer": "https://siansahil.com/commission" },
        }))
        .unwrap()
    }

    #[test]
    fn fields_are_kept_in_order_with_name_email_and_files() {
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG fake");
        let message = check(submission(json!([
            { "fieldId": "name", "fieldName": "Name", "fieldType": "text", "value": " Ada " },
            { "fieldId": "email", "fieldName": "Email", "fieldType": "email", "value": "ada@example.com" },
            { "fieldId": "size", "fieldName": "Size", "fieldType": "dropdown", "section": "Painting", "value": ["24 x 36", "Large"] },
            { "fieldId": "rush", "fieldName": "Rush", "fieldType": "checkbox", "value": true },
            { "fieldId": "refs", "fieldName": "References", "fieldType": "file",
              "value": [{ "filename": "../../me.png", "contentType": "image/png", "content": png }] },
        ])))
        .unwrap();
        assert_eq!(message.name.as_deref(), Some("Ada"));
        assert_eq!(message.email.as_deref(), Some("ada@example.com"));
        assert_eq!(message.page_url.as_deref(), Some("https://siansahil.com/commission"));
        assert_eq!(message.fields[2], json!({ "name": "Size", "section": "Painting", "value": "24 x 36, Large" }));
        assert_eq!(message.fields[3]["value"], "Yes");
        assert_eq!(message.attachments.len(), 1);
        assert_eq!(message.attachments[0].filename, "me.png");
        assert_eq!(message.attachments[0].bytes, b"\x89PNG fake");
        assert_eq!(message.fields[4]["attachments"][0]["contentType"], "image/png");
    }

    #[test]
    fn bad_input_is_refused_or_tidied() {
        assert!(check(submission(json!([]))).is_err(), "empty");
        let bad_file = json!([{ "fieldName": "File", "value": [{ "filename": "a", "contentType": "x", "content": "%%%" }] }]);
        assert!(check(submission(bad_file)).is_err(), "not base64");
        assert_eq!(clean_content_type("text/html; charset=utf-8"), "application/octet-stream");
        assert_eq!(clean_content_type("image/JPEG"), "image/jpeg");
        assert_eq!(clean_filename("C:\\Users\\x\\..\\"), "file");
        let not_email = check(submission(json!([{ "fieldId": "email", "fieldName": "Email", "fieldType": "email", "value": "nope" }]))).unwrap();
        assert!(not_email.email.is_none());
    }
}
