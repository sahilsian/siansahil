//! Emails written in the dashboard and sent to a site's mailing list (e.g. a print
//! drop): what one contains, and how it's turned into a designed HTML email (plus a
//! plain-text copy) in the site's own colours.
//!
//! The message body uses the same small markdown subset as the websites' rich text:
//! `#` headings, `- ` / `1. ` list items, a line that is only `![alt](src)` is an
//! image, other lines are paragraphs, with inline `**bold**`, `*italic*` and
//! `[label](href)`.

use serde_json::Value;

/// What the dashboard sends: one email to the list.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Campaign {
    pub subject: String,
    /// The grey line inboxes show after the subject.
    #[serde(default)]
    pub preheader: String,
    #[serde(default)]
    pub heading: String,
    /// Markdown subset (see the module docs).
    #[serde(default)]
    pub body: String,
    /// The large picture at the top (e.g. the print).
    #[serde(default)]
    pub image: Option<CampaignImage>,
    /// The call to action under the text, e.g. "Shop the drop" → the print's page.
    #[serde(default)]
    pub button: Option<CampaignButton>,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CampaignImage {
    pub url: String,
    #[serde(default)]
    pub alt: String,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CampaignButton {
    pub label: String,
    pub url: String,
}

const MAX_SUBJECT: usize = 200;
const MAX_LINE: usize = 300;
const MAX_BODY: usize = 50_000;

impl Campaign {
    /// Check it can be sent. Messages are shown to the person writing the email.
    pub fn validate(&self, site_url: &str) -> Result<(), String> {
        let subject = self.subject.trim();
        if subject.is_empty() {
            return Err("Give the email a subject.".into());
        }
        if subject.chars().count() > MAX_SUBJECT || subject.contains(['\r', '\n']) {
            return Err(format!("Keep the subject to one line of at most {MAX_SUBJECT} characters."));
        }
        if self.preheader.chars().count() > MAX_LINE || self.heading.chars().count() > MAX_LINE {
            return Err(format!("Keep the heading and preview text under {MAX_LINE} characters."));
        }
        if self.body.len() > MAX_BODY {
            return Err("The message is too long.".into());
        }
        if self.heading.trim().is_empty() && self.body.trim().is_empty() && self.image.is_none() {
            return Err("Write a message (or add a heading or picture) before sending.".into());
        }
        if let Some(image) = &self.image {
            if absolute_url(&image.url, site_url).is_none() {
                return Err("The picture's address isn't one an email can load.".into());
            }
        }
        if let Some(button) = &self.button {
            if button.label.trim().is_empty() || button.label.chars().count() > 60 {
                return Err("Give the button a short label (at most 60 characters).".into());
            }
            if absolute_url(&button.url, site_url).is_none() {
                return Err("The button's link must be a web address (https://…) or a page on your site (/prints/…).".into());
            }
        }
        Ok(())
    }
}

/// The finished email for one recipient.
pub struct Rendered {
    pub html: String,
    pub text: String,
}

/// The parts of the site document the email uses.
pub struct SiteLook {
    pub name: String,
    /// e.g. `https://siansahil.com` (no trailing slash).
    pub url: String,
    /// Postal address for the footer (`contact.address`), which anti-spam laws ask for.
    pub address: Option<String>,
    outer: String,
    card: String,
    text: String,
    muted: String,
    link: String,
    button_bg: String,
    button_text: String,
    font: String,
}

impl SiteLook {
    pub fn from_site(site: &Value) -> Self {
        let colors = &site["theme"]["colors"];
        let color = |key: &str, fallback: &str| {
            colors[key].as_str().filter(|c| safe_color(c)).unwrap_or(fallback).to_string()
        };
        let text = color("textPrimary", "#1a1a1a");
        let link = colors["link"].as_str().filter(|c| safe_color(c) && *c != "inherit").map(str::to_string).unwrap_or_else(|| text.clone());
        let font = site["theme"]["fonts"]["body"]
            .as_str()
            .filter(|f| !f.is_empty() && f.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-'))
            .map(|f| format!("'{f}', Georgia, 'Times New Roman', serif"))
            .unwrap_or_else(|| "Georgia, 'Times New Roman', serif".into());
        Self {
            name: site["name"].as_str().unwrap_or("Our studio").trim().to_string(),
            url: site["url"].as_str().unwrap_or("").trim().trim_end_matches('/').to_string(),
            address: site["contact"]["address"].as_str().map(str::trim).filter(|a| !a.is_empty()).map(str::to_string),
            outer: color("paper", "#EDEDED"),
            card: color("background", "#ffffff"),
            muted: color("textSecondary", "#666666"),
            button_bg: color("buttonBackground", "#191515"),
            button_text: color("buttonText", "#ffffff"),
            text,
            link,
            font,
        }
    }
}

/// Plain colour values only (no `;`, quotes, `url()`, …), as on the websites.
fn safe_color(value: &str) -> bool {
    let v = value.trim();
    if let Some(hex) = v.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    let functional = ["rgb(", "rgba(", "hsl(", "hsla("].iter().any(|p| v.starts_with(p)) && v.ends_with(')');
    if functional {
        let inner = &v[v.find('(').unwrap() + 1..v.len() - 1];
        return inner.chars().all(|c| c.is_ascii_digit() || " .,%/".contains(c));
    }
    !v.is_empty() && v.chars().all(|c| c.is_ascii_alphabetic())
}

/// A web address an email can use: `http(s)://…` as is, a site path (`/prints/x`) on the site's address.
pub fn absolute_url(url: &str, site_url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || matches!(c, '"' | '<' | '>' | '\'' | '`')) {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(url.to_string());
    }
    if url.starts_with('/') && !url.starts_with("//") && !site_url.is_empty() {
        return Some(format!("{site_url}{url}"));
    }
    None
}

/// Links in the message text may also be email addresses or phone numbers.
fn link_url(href: &str, site_url: &str) -> Option<String> {
    let lower = href.trim().to_ascii_lowercase();
    if (lower.starts_with("mailto:") || lower.starts_with("tel:")) && !href.contains(['"', '<', '>', ' ']) {
        return Some(href.trim().to_string());
    }
    absolute_url(href, site_url)
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

// ------------------------------------------------------------------ markdown

enum Inline {
    Text(String),
    Bold(String),
    Italic(String),
    Link(String, String),
}

/// Same rules as the websites' tokenizer: [label](href) | **bold** | *italic*.
fn inline_tokens(text: &str) -> Vec<Inline> {
    let mut tokens = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let matched = match c {
            '[' => rest.find("](").and_then(|mid| {
                let label = &rest[1..mid];
                let after = &rest[mid + 2..];
                let end = after.find(')')?;
                (!label.is_empty() && !label.contains(']')).then(|| {
                    (Inline::Link(label.to_string(), after[..end].to_string()), mid + 2 + end + 1)
                })
            }),
            '*' if rest.starts_with("**") => rest[2..].find("**").filter(|&end| end > 0).map(|end| {
                (Inline::Bold(rest[2..2 + end].to_string()), 2 + end + 2)
            }),
            '*' => {
                let inner = &rest[1..];
                let starts_ok = inner.chars().next().is_some_and(|c| c != '*' && !c.is_whitespace());
                inner.find('*').filter(|&end| starts_ok && end > 0 && !inner[..end].ends_with(char::is_whitespace)).map(|end| {
                    (Inline::Italic(inner[..end].to_string()), 1 + end + 1)
                })
            }
            _ => None,
        };
        match matched {
            Some((token, len)) => {
                if !plain.is_empty() {
                    tokens.push(Inline::Text(std::mem::take(&mut plain)));
                }
                tokens.push(token);
                rest = &rest[len..];
            }
            None => {
                plain.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        tokens.push(Inline::Text(plain));
    }
    tokens
}

fn inline_html(text: &str, look: &SiteLook) -> String {
    inline_tokens(text)
        .into_iter()
        .map(|token| match token {
            Inline::Text(t) => esc(&t),
            Inline::Bold(t) => format!("<strong>{}</strong>", esc(&t)),
            Inline::Italic(t) => format!("<em>{}</em>", esc(&t)),
            Inline::Link(label, href) => match link_url(&href, &look.url) {
                Some(href) => format!(
                    r#"<a href="{}" style="color:{};text-decoration:underline;">{}</a>"#,
                    esc(&href),
                    look.link,
                    esc(&label)
                ),
                None => esc(&label),
            },
        })
        .collect()
}

fn inline_text(text: &str, site_url: &str) -> String {
    inline_tokens(text)
        .into_iter()
        .map(|token| match token {
            Inline::Text(t) | Inline::Bold(t) | Inline::Italic(t) => t,
            Inline::Link(label, href) => match link_url(&href, site_url) {
                Some(href) => format!("{label} ({href})"),
                None => label,
            },
        })
        .collect()
}

enum Block {
    Heading(usize, String),
    Paragraph(String),
    Image(String, String),
    List(bool, Vec<String>),
}

/// "![alt](src)" alone on a line.
fn image_line(line: &str) -> Option<(String, String)> {
    let inner = line.strip_prefix("![")?.strip_suffix(')')?;
    let mid = inner.find("](")?;
    let (alt, src) = (&inner[..mid], &inner[mid + 2..]);
    (!alt.contains(']') && !src.is_empty() && !src.contains(char::is_whitespace)).then(|| (alt.to_string(), src.to_string()))
}

fn list_item(line: &str) -> Option<(bool, &str)> {
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some((false, rest.trim()));
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        if let Some(rest) = line[digits..].strip_prefix(". ") {
            return Some((true, rest.trim()));
        }
    }
    None
}

fn blocks(markdown: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for line in markdown.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some((alt, src)) = image_line(line) {
            out.push(Block::Image(alt, src));
        } else if let Some((ordered, item)) = list_item(line) {
            match out.last_mut() {
                Some(Block::List(o, items)) if *o == ordered => items.push(item.to_string()),
                _ => out.push(Block::List(ordered, vec![item.to_string()])),
            }
        } else if line.starts_with('#') {
            let level = line.chars().take_while(|&c| c == '#').count();
            match line[level..].strip_prefix(' ') {
                Some(text) if level <= 6 => out.push(Block::Heading(level, text.trim().to_string())),
                _ => out.push(Block::Paragraph(line.to_string())),
            }
        } else {
            out.push(Block::Paragraph(line.to_string()));
        }
    }
    out
}

fn body_html(markdown: &str, look: &SiteLook) -> String {
    let p = "margin:0 0 18px;font-size:17px;line-height:1.65;";
    blocks(markdown)
        .into_iter()
        .map(|block| match block {
            Block::Heading(level, text) => {
                let size = match level {
                    1 => 26,
                    2 => 22,
                    _ => 19,
                };
                format!(
                    r#"<h{tag} style="margin:28px 0 12px;font-size:{size}px;line-height:1.3;font-weight:normal;">{}</h{tag}>"#,
                    inline_html(&text, look),
                    tag = level.clamp(2, 4),
                )
            }
            Block::Paragraph(text) => format!(r#"<p style="{p}">{}</p>"#, inline_html(&text, look)),
            Block::Image(alt, src) => match absolute_url(&src, &look.url) {
                Some(src) => format!(
                    r#"<img src="{}" alt="{}" width="520" style="display:block;width:100%;max-width:520px;height:auto;border:0;margin:8px 0 22px;">"#,
                    esc(&src),
                    esc(&alt)
                ),
                None => String::new(),
            },
            Block::List(ordered, items) => {
                let tag = if ordered { "ol" } else { "ul" };
                let items: String = items
                    .iter()
                    .map(|i| format!(r#"<li style="margin:0 0 6px;">{}</li>"#, inline_html(i, look)))
                    .collect();
                format!(r#"<{tag} style="{p}padding-left:22px;">{items}</{tag}>"#)
            }
        })
        .collect()
}

fn body_text(markdown: &str, site_url: &str) -> String {
    blocks(markdown)
        .into_iter()
        .filter_map(|block| match block {
            Block::Heading(_, text) => Some(inline_text(&text, site_url).to_uppercase()),
            Block::Paragraph(text) => Some(inline_text(&text, site_url)),
            Block::Image(..) => None,
            Block::List(ordered, items) => Some(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| {
                        let marker = if ordered { format!("{}.", i + 1) } else { "-".into() };
                        format!("{marker} {}", inline_text(item, site_url))
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The grey line inboxes show after the subject: the preview text if one is set, else the
/// start of the message (as plain text on one line, about 140 characters).
fn inbox_preview(campaign: &Campaign) -> String {
    let set = campaign.preheader.trim();
    if !set.is_empty() {
        return set.to_string();
    }
    // Words only: link text without its address, no pictures.
    let words = |text: &str| -> String {
        inline_tokens(text)
            .into_iter()
            .map(|token| match token {
                Inline::Text(t) | Inline::Bold(t) | Inline::Italic(t) | Inline::Link(t, _) => t,
            })
            .collect()
    };
    let mut parts = vec![words(campaign.heading.trim())];
    for block in blocks(&campaign.body) {
        match block {
            Block::Heading(_, text) | Block::Paragraph(text) => parts.push(words(&text)),
            Block::List(_, items) => parts.extend(items.iter().map(|i| words(i))),
            Block::Image(..) => {}
        }
    }
    let flat = parts.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 140 {
        return flat;
    }
    let cut: String = flat.chars().take(140).collect();
    let cut = cut.rsplit_once(' ').map(|(head, _)| head).unwrap_or(&cut);
    format!("{}…", cut.trim_end_matches([',', '.', ';', ':']))
}

// ------------------------------------------------------------------ template

/// What the bottom of the email says.
pub enum Footer<'a> {
    /// A mailing list email: why they got it, and their own unsubscribe link.
    Unsubscribe(&'a str),
    /// A message to a buyer about their order (by its reference, e.g. "3F9A21C7"): no
    /// unsubscribe, since it isn't marketing.
    Order(&'a str),
}

/// The whole email, for one recipient (their own unsubscribe link).
pub fn render(campaign: &Campaign, look: &SiteLook, unsubscribe_url: &str) -> Rendered {
    render_with(campaign, look, &Footer::Unsubscribe(unsubscribe_url))
}

/// The whole email, with the given footer.
pub fn render_with(campaign: &Campaign, look: &SiteLook, footer_kind: &Footer<'_>) -> Rendered {
    let site_link = if look.url.is_empty() { "#".to_string() } else { look.url.clone() };
    let domain = look.url.split("://").nth(1).unwrap_or(&look.url).to_string();
    let button = campaign
        .button
        .as_ref()
        .and_then(|b| absolute_url(&b.url, &look.url).map(|url| (b.label.trim().to_string(), url)));
    let image = campaign
        .image
        .as_ref()
        .and_then(|i| absolute_url(&i.url, &look.url).map(|url| (url, i.alt.trim().to_string())));
    let heading = campaign.heading.trim();
    let font = esc(&look.font);

    let mut html = String::new();
    html.push_str(&format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light">
<meta name="supported-color-schemes" content="light">
<title>{subject}</title>
</head>
<body style="margin:0;padding:0;background-color:{outer};-webkit-text-size-adjust:100%;">
<div style="display:none;max-height:0;overflow:hidden;opacity:0;mso-hide:all;">{preheader}{spacer}</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="background-color:{outer};">
<tr><td align="center" style="padding:32px 12px;">
<table role="presentation" width="600" cellpadding="0" cellspacing="0" border="0" style="width:100%;max-width:600px;background-color:{card};">
<tr><td align="center" style="padding:30px 40px 26px;font-family:{font};font-size:15px;letter-spacing:3px;text-transform:uppercase;color:{text};">
<a href="{site_link}" style="color:{text};text-decoration:none;">{name}</a>
</td></tr>
"#,
        subject = esc(campaign.subject.trim()),
        outer = look.outer,
        card = look.card,
        text = look.text,
        preheader = esc(&inbox_preview(campaign)),
        // After the preview: keeps inboxes from running on into the email's header text.
        spacer = "&#8199;&#65279;&#847; ".repeat(40),
        site_link = esc(&site_link),
        name = esc(&look.name),
    ));

    if let Some((src, alt)) = &image {
        let img = format!(
            r#"<img src="{}" alt="{}" width="600" style="display:block;width:100%;max-width:600px;height:auto;border:0;">"#,
            esc(src),
            esc(alt)
        );
        let linked = match &button {
            Some((_, url)) => format!(r#"<a href="{}">{img}</a>"#, esc(url)),
            None => img,
        };
        html.push_str(&format!("<tr><td style=\"padding:0;\">{linked}</td></tr>\n"));
    }

    html.push_str(&format!(
        r#"<tr><td style="padding:40px 48px {bottom}px;font-family:{font};color:{text};">
"#,
        bottom = if button.is_some() { 12 } else { 40 },
        text = look.text,
    ));
    if !heading.is_empty() {
        html.push_str(&format!(
            r#"<h1 style="margin:0 0 20px;font-size:32px;line-height:1.2;font-weight:normal;color:{};">{}</h1>
"#,
            look.text,
            esc(heading)
        ));
    }
    html.push_str(&body_html(&campaign.body, look));
    html.push_str("</td></tr>\n");

    if let Some((label, url)) = &button {
        html.push_str(&format!(
            r#"<tr><td align="center" style="padding:12px 48px 48px;">
<table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr>
<td align="center" bgcolor="{bg}" style="background-color:{bg};border-radius:6px;">
<a href="{url}" style="display:inline-block;padding:15px 36px;font-family:{font};font-size:17px;font-weight:bold;color:{fg};text-decoration:none;border-radius:6px;">{label}</a>
</td></tr></table>
</td></tr>
"#,
            bg = look.button_bg,
            fg = look.button_text,
            url = esc(url),
            label = esc(label),
        ));
    }

    let address = look.address.as_deref().map(|a| format!("{}<br>", esc(a).replace('\n', "<br>"))).unwrap_or_default();
    let at = if domain.is_empty() {
        String::new()
    } else {
        format!(r#" at <a href="{}" style="color:{};text-decoration:underline;">{}</a>"#, esc(&site_link), look.muted, esc(&domain))
    };
    html.push_str(&format!(
        r#"</table>
<table role="presentation" width="600" cellpadding="0" cellspacing="0" border="0" style="width:100%;max-width:600px;">
<tr><td align="center" style="padding:24px 32px 8px;font-family:{font};font-size:13px;line-height:1.6;color:{muted};">
{why}<br>
{address}{unsubscribe}
</td></tr>
</table>
</td></tr>
</table>
</body>
</html>
"#,
        muted = look.muted,
        why = match footer_kind {
            Footer::Unsubscribe(_) => format!("You're receiving this because you joined the {} mailing list{at}.", esc(&look.name)),
            Footer::Order(reference) => format!(
                "This message is about your order #{} from {}{at}. Reply to this email to answer.",
                esc(reference),
                esc(&look.name)
            ),
        },
        unsubscribe = match footer_kind {
            Footer::Unsubscribe(url) => format!(r#"<a href="{}" style="color:{};text-decoration:underline;">Unsubscribe</a>"#, esc(url), look.muted),
            Footer::Order(_) => String::new(),
        },
    ));

    // Plain-text copy for inboxes that don't show HTML.
    let mut text = Vec::new();
    if !heading.is_empty() {
        text.push(heading.to_string());
    }
    let body = body_text(&campaign.body, &look.url);
    if !body.is_empty() {
        text.push(body);
    }
    if let Some((label, url)) = &button {
        text.push(format!("{label}: {url}"));
    }
    let at_domain = if domain.is_empty() { String::new() } else { format!(" at {domain}") };
    let mut footer = match footer_kind {
        Footer::Unsubscribe(_) => format!("You're receiving this because you joined the {} mailing list{at_domain}.", look.name),
        Footer::Order(reference) => {
            format!("This message is about your order #{reference} from {}{at_domain}. Reply to this email to answer.", look.name)
        }
    };
    if let Some(address) = &look.address {
        footer.push_str(&format!("\n{address}"));
    }
    if let Footer::Unsubscribe(url) = footer_kind {
        footer.push_str(&format!("\nUnsubscribe: {url}"));
    }
    text.push(format!("--\n{footer}"));

    Rendered { html, text: text.join("\n\n") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inbox_preview_is_the_start_of_the_message_when_none_is_set() {
        let mut c = Campaign { subject: "Drop".into(), preheader: String::new(), heading: String::new(), body: String::new(), image: None, button: None };
        c.body = "![Mount Pleasant](https://x.com/a.jpg)

Hello **friends**, my [prints](/prints) are

almost here.".into();
        assert_eq!(inbox_preview(&c), "Hello friends, my prints are almost here.");
        c.body = "word ".repeat(60);
        let long = inbox_preview(&c);
        assert!(long.ends_with("word…") && long.chars().count() <= 141, "{long}");
        c.preheader = " Only 15 copies ".into();
        assert_eq!(inbox_preview(&c), "Only 15 copies");
    }
    use serde_json::json;

    fn look() -> SiteLook {
        SiteLook::from_site(&json!({
            "name": "Acme Art",
            "url": "https://acme.test/",
            "theme": { "colors": { "paper": "#EDEDED", "link": "#2563EB", "buttonBackground": "red; background:url(x)" }, "fonts": { "body": "Inria Serif" } },
            "contact": { "address": "1 Main St\nVancouver BC" }
        }))
    }

    fn campaign() -> Campaign {
        Campaign {
            subject: "New print: <Sunflowers>".into(),
            preheader: "Only 15 copies".into(),
            heading: "Sunflowers".into(),
            body: "Hello **friends**, see [the print](/prints/sunflowers).\n\n- One\n- Two\n![detail](/media/a.jpg)\n<script>x</script>".into(),
            image: Some(CampaignImage { url: "/media/print.jpg".into(), alt: "Sunflowers".into() }),
            button: Some(CampaignButton { label: "Shop the drop".into(), url: "/prints/sunflowers".into() }),
        }
    }

    #[test]
    fn renders_site_links_images_and_unsubscribe() {
        let r = render(&campaign(), &look(), "https://api.test/unsub?token=abc");
        assert!(r.html.contains(r#"src="https://acme.test/media/print.jpg""#));
        assert!(r.html.contains(r#"href="https://acme.test/prints/sunflowers""#));
        assert!(r.html.contains("<strong>friends</strong>"));
        assert!(r.html.contains(r#"src="https://acme.test/media/a.jpg""#));
        assert!(r.html.contains("https://api.test/unsub?token=abc"));
        assert!(r.html.contains("1 Main St<br>Vancouver BC"));
        assert!(r.html.contains("&lt;script&gt;"), "text is escaped");
        assert!(!r.html.contains("url(x)"), "unsafe colours are ignored");
        assert!(r.text.contains("Shop the drop: https://acme.test/prints/sunflowers"));
        assert!(r.text.contains("the print (https://acme.test/prints/sunflowers)"));
        assert!(r.text.contains("Unsubscribe: https://api.test/unsub?token=abc"));
    }

    #[test]
    fn refuses_unsafe_or_empty_campaigns() {
        let site = "https://acme.test";
        assert!(campaign().validate(site).is_ok());
        let mut c = campaign();
        c.subject = "  ".into();
        assert!(c.validate(site).is_err());
        let mut c = campaign();
        c.button = Some(CampaignButton { label: "Go".into(), url: "javascript:alert(1)".into() });
        assert!(c.validate(site).is_err());
        let mut c = campaign();
        c.image = Some(CampaignImage { url: "//evil.test/x.png".into(), alt: String::new() });
        assert!(c.validate(site).is_err());
        let mut c = campaign();
        c.subject = "Hi\r\nBcc: x".into();
        assert!(c.validate(site).is_err());
    }

    #[test]
    fn inline_rules_match_the_websites() {
        assert!(matches!(&inline_tokens("a * b *")[..], [Inline::Text(_)]));
        assert!(matches!(&inline_tokens("*x*")[..], [Inline::Italic(t)] if t == "x"));
        assert!(matches!(&inline_tokens("**x**")[..], [Inline::Bold(t)] if t == "x"));
        assert_eq!(inline_html("[x](javascript:alert(1))", &look()), "x)");
    }
}
