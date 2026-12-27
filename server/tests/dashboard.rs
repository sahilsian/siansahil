mod common;

use common::{spawn_app, spawn_app_with_r2, TestApp};
use wiremock::matchers::{header, header_exists, method, path, path_regex};
use wiremock::{Mock, ResponseTemplate};
use reqwest::{Method, StatusCode};
use serde_json::{json, Value};

const PASSWORD: &str = "a long and memorable passphrase";

// Smallest valid 1x1 PNG.
const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01,
    0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41,
    0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// A browser-like client: keeps cookies, marks requests as coming from the dashboard.
struct Browser<'a> {
    app: &'a TestApp,
    http: reqwest::Client,
}

impl<'a> Browser<'a> {
    fn new(app: &'a TestApp) -> Self {
        Self { app, http: reqwest::Client::builder().cookie_store(true).build().unwrap() }
    }

    async fn send(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut request = self
            .http
            .request(method, format!("{}/api/v1/dashboard{path}", self.app.address))
            .header("X-Dashboard-Request", "1");
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        (status, response.json::<Value>().await.unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.send(Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, Some(body)).await
    }

    async fn put(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(Method::PUT, path, Some(body)).await
    }

    async fn delete(&self, path: &str) -> (StatusCode, Value) {
        self.send(Method::DELETE, path, None).await
    }

    async fn upload(&self, site: &str, bytes: &'static [u8]) -> (StatusCode, Value) {
        let response = self
            .http
            .post(format!("{}/api/v1/dashboard/sites/{site}/media?name=photo.png", self.app.address))
            .header("X-Dashboard-Request", "1")
            .header("Content-Type", "application/octet-stream")
            .body(bytes)
            .send()
            .await
            .unwrap();
        let status = response.status();
        (status, response.json::<Value>().await.unwrap_or(Value::Null))
    }
}

async fn admin_put(app: &TestApp, path: &str, body: Value) -> (StatusCode, Value) {
    let response = reqwest::Client::new()
        .request(Method::PUT, format!("{}/api/v1/admin{path}", app.address))
        .bearer_auth(&app.admin_key)
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status();
    (status, response.json::<Value>().await.unwrap_or(Value::Null))
}

async fn admin_post(app: &TestApp, path: &str, body: Value) -> (StatusCode, Value) {
    let response = reqwest::Client::new()
        .post(format!("{}/api/v1/admin{path}", app.address))
        .bearer_auth(&app.admin_key)
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status();
    (status, response.json::<Value>().await.unwrap_or(Value::Null))
}

/// Two sites with a site document, a home page, a curated gallery and one artwork each.
async fn seed_sites(app: &TestApp) {
    for site in ["acme", "other"] {
        admin_post(app, "/tenants", json!({ "id": site })).await;
        admin_put(app, &format!("/tenants/{site}/documents/site/main"), json!({ "$type": "site", "name": format!("{site} art") })).await;
        admin_put(
            app,
            &format!("/tenants/{site}/documents/page/home"),
            json!({
                "$type": "page", "slug": "home",
                "blocks": [{ "type": "hero", "title": "Hello", "primary": { "label": "Gallery", "to": "/products" } }]
            }),
        )
        .await;
        admin_put(
            app,
            &format!("/tenants/{site}/documents/collection/gallery"),
            json!({ "$type": "collection", "id": "gallery", "title": "Gallery", "filter": { "type": "curated", "productSlugs": ["old"] } }),
        )
        .await;
        admin_put(
            app,
            &format!("/tenants/{site}/documents/product/old"),
            json!({ "$type": "product", "slug": "old", "title": "Old", "category": "paint", "images": [], "tabs": [] }),
        )
        .await;
    }
}

async fn sign_in<'a>(app: &'a TestApp, username: &str, password: &str) -> Browser<'a> {
    let browser = Browser::new(app);
    let (status, body) = browser.post("/auth/login", json!({ "username": username, "password": password })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    browser
}

/// Superadmin account (created with the admin API key), signed in.
async fn superadmin(app: &TestApp) -> Browser<'_> {
    let (status, body) =
        admin_post(app, "/dashboard-users", json!({ "username": "boss", "role": "superadmin", "password": PASSWORD })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(body["password"].is_null(), "a chosen password is never echoed back");
    sign_in(app, "boss", PASSWORD).await
}

/// Editor for `acme`, created by the superadmin, signed in.
async fn editor<'a>(app: &'a TestApp, boss: &Browser<'a>) -> Browser<'a> {
    let (status, body) = boss
        .post("/admin/users", json!({ "username": "Artist", "password": PASSWORD, "siteId": "acme", "email": " Artist@Example.com" }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["username"], "artist");
    assert_eq!(body["user"]["email"], "artist@example.com");
    sign_in(app, "artist", PASSWORD).await
}

// ---------------------------------------------------------------- accounts

#[actix_web::test]
async fn superadmins_create_accounts_that_can_sign_in_and_out() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let (status, me) = boss.get("/me").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["user"]["role"], "superadmin");
    assert_eq!(me["sites"].as_array().unwrap().len(), 2);

    let artist = editor(&app, &boss).await;
    let (_, me) = artist.get("/me").await;
    assert_eq!(me["user"]["role"], "editor");
    assert_eq!(me["sites"], json!([{ "id": "acme", "name": "acme art", "url": null }]));

    // Sign out, then back in with the username (case-insensitive).
    let (status, _) = artist.post("/auth/logout", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(artist.get("/me").await.0, StatusCode::UNAUTHORIZED);
    let (status, _) = artist.post("/auth/login", json!({ "username": "ARTIST", "password": PASSWORD })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(artist.get("/me").await.0, StatusCode::OK);
}

#[actix_web::test]
async fn the_admin_api_can_generate_a_strong_password() {
    let app = spawn_app().await;
    let (status, body) = admin_post(&app, "/dashboard-users", json!({ "username": "boss", "role": "superadmin" })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let password = body["password"].as_str().unwrap();
    assert_eq!(password.len(), 24);
    sign_in(&app, "boss", password).await;
}

#[actix_web::test]
async fn passwords_and_session_tokens_are_never_stored_in_plain_text() {
    let app = spawn_app().await;
    let _boss = superadmin(&app).await;
    let (hash,): (String,) = sqlx::query_as("SELECT password_hash FROM dashboard_users").fetch_one(&app.db_pool).await.unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert!(!hash.contains(PASSWORD));
    let (len,): (i32,) =
        sqlx::query_as("SELECT length(token_hash) FROM dashboard_sessions").fetch_one(&app.db_pool).await.unwrap();
    assert_eq!(len, 32, "only a SHA-256 of the session token is stored");
}

#[actix_web::test]
async fn weak_passwords_bad_usernames_and_duplicates_are_refused() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    for (username, password) in [("artist", "too short"), ("artist", "artist-artist-artist"), ("a", PASSWORD), ("bad name", PASSWORD)] {
        let (status, _) = boss.post("/admin/users", json!({ "username": username, "password": password, "siteId": "acme" })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{username} / {password}");
    }
    let (status, _) = boss.post("/admin/users", json!({ "username": "BOSS", "password": PASSWORD, "siteId": "acme" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = boss.post("/admin/users", json!({ "username": "artist", "password": PASSWORD, "siteId": "nope" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn changing_your_password_signs_out_your_other_devices() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let laptop = editor(&app, &boss).await;
    let phone = sign_in(&app, "artist", PASSWORD).await;
    const NEW: &str = "an even longer and newer passphrase";

    let (status, _) = laptop.post("/auth/password", json!({ "currentPassword": "wrong wrong wrong!", "newPassword": NEW })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = laptop.post("/auth/password", json!({ "currentPassword": PASSWORD, "newPassword": "short" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = laptop.post("/auth/password", json!({ "currentPassword": PASSWORD, "newPassword": NEW })).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    assert_eq!(laptop.get("/me").await.0, StatusCode::OK, "the device that changed it stays signed in");
    assert_eq!(phone.get("/me").await.0, StatusCode::UNAUTHORIZED, "other devices are signed out");
    let (status, _) = Browser::new(&app).post("/auth/login", json!({ "username": "artist", "password": PASSWORD })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    sign_in(&app, "artist", NEW).await;
}

#[actix_web::test]
async fn a_superadmin_reset_signs_the_user_out_everywhere() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let (_, accounts) = boss.get("/admin/accounts").await;
    let id = accounts["users"].as_array().unwrap().iter().find(|u| u["username"] == "artist").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (status, _) = boss.put(&format!("/admin/users/{id}/password"), json!({ "password": "x" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = boss.put(&format!("/admin/users/{id}/password"), json!({ "password": "a brand new reset passphrase" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(artist.get("/me").await.0, StatusCode::UNAUTHORIZED);

    // Editors can't reset anyone's password.
    let artist = sign_in(&app, "artist", "a brand new reset passphrase").await;
    let (status, _) = artist.put(&format!("/admin/users/{id}/password"), json!({ "password": "another long passphrase" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn repeated_wrong_passwords_lock_the_username() {
    let app = spawn_app().await;
    let _boss = superadmin(&app).await;
    let guesser = Browser::new(&app);
    // Three tries…
    for _ in 0..3 {
        let (status, body) = guesser.post("/auth/login", json!({ "username": "boss", "password": "not the password at all" })).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"], "invalid_credentials");
    }
    // …then even the right password is refused while locked.
    let (status, _) = guesser.post("/auth/login", json!({ "username": "boss", "password": PASSWORD })).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[actix_web::test]
async fn unknown_users_get_the_same_answer_as_wrong_passwords() {
    let app = spawn_app().await;
    let browser = Browser::new(&app);
    let (status, body) = browser.post("/auth/login", json!({ "username": "nobody", "password": PASSWORD })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"], "invalid_credentials");
}

// ---------------------------------------------------------------- access control

#[actix_web::test]
async fn signed_out_requests_are_refused() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let browser = Browser::new(&app);
    for path in ["/me", "/sites/acme/documents", "/sites/acme/artworks", "/admin/accounts"] {
        assert_eq!(browser.get(path).await.0, StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[actix_web::test]
async fn requests_without_the_dashboard_header_are_refused() {
    let app = spawn_app().await;
    let boss = superadmin(&app).await;
    // Same cookies, but no X-Dashboard-Request header: what a cross-site form post looks like.
    let response = boss
        .http
        .post(format!("{}/api/v1/dashboard/admin/users", app.address))
        .json(&json!({ "username": "sneaky", "password": "a long and memorable passphrase", "siteId": "acme" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let cross_site = boss
        .http
        .post(format!("{}/api/v1/dashboard/auth/logout", app.address))
        .header("X-Dashboard-Request", "1")
        .header("Sec-Fetch-Site", "cross-site")
        .send()
        .await
        .unwrap();
    assert_eq!(cross_site.status(), StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn editors_only_reach_their_own_site_and_not_superadmin_tools() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;

    assert_eq!(artist.get("/sites/acme/documents/page/home").await.0, StatusCode::OK);
    for path in ["/sites/other/documents", "/sites/other/documents/page/home", "/sites/other/artworks", "/admin/accounts"] {
        assert_eq!(artist.get(path).await.0, StatusCode::FORBIDDEN, "{path}");
    }
    let (status, _) = artist.post("/admin/users", json!({ "username": "friend", "password": PASSWORD, "siteId": "acme" })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = artist.delete("/sites/other/artworks/old").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // The superadmin can reach both.
    assert_eq!(boss.get("/sites/other/documents/page/home").await.0, StatusCode::OK);
}

#[actix_web::test]
async fn removing_a_user_signs_them_out() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let (_, accounts) = boss.get("/admin/accounts").await;
    let artist_id = accounts["users"].as_array().unwrap().iter().find(|u| u["username"] == "artist").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(boss.delete(&format!("/admin/users/{artist_id}")).await.0, StatusCode::NO_CONTENT);
    assert_eq!(artist.get("/me").await.0, StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------- text editing

#[actix_web::test]
async fn text_can_change_but_structure_and_links_cannot() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;

    let (_, doc) = artist.get("/sites/acme/documents/page/home").await;
    let version = doc["version"].as_i64().unwrap();
    let mut data = doc["data"].clone();
    data["blocks"][0]["title"] = json!("Welcome!");
    data["blocks"][0]["primary"]["label"] = json!("See the work");
    let (status, saved) = artist.put("/sites/acme/documents/page/home", json!({ "data": data, "baseVersion": version })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let public = reqwest::get(format!("{}/api/v1/content/acme/pages/home", app.address)).await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(public["blocks"][0]["title"], "Welcome!");

    let new_version = saved["version"].as_i64().unwrap();
    let mut link = saved["data"].clone();
    link["blocks"][0]["primary"]["to"] = json!("https://evil.example");
    let mut extra_block = saved["data"].clone();
    extra_block["blocks"].as_array_mut().unwrap().push(json!({ "type": "richText", "body": "x" }));
    for bad in [link, extra_block] {
        let (status, _) = artist.put("/sites/acme/documents/page/home", json!({ "data": bad, "baseVersion": new_version })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    // Saving on top of an old version is refused rather than overwriting.
    let (status, _) = artist.put("/sites/acme/documents/page/home", json!({ "data": data, "baseVersion": version })).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

// ---------------------------------------------------------------- artworks & images

#[actix_web::test]
async fn artworks_can_be_created_updated_and_deleted() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;

    let (status, image) = artist.upload("acme", PNG_1X1).await;
    assert_eq!(status, StatusCode::CREATED, "{image}");
    let served = reqwest::get(image["url"].as_str().unwrap()).await.unwrap();
    assert_eq!(served.status(), StatusCode::OK);
    assert_eq!(served.headers()["content-type"], "image/png");
    assert_eq!(served.bytes().await.unwrap().as_ref(), PNG_1X1);

    let artwork = json!({
        "title": "Sunflowers",
        "description": "Oil on canvas",
        "category": "paint",
        "images": [image],
        "tabs": [{ "title": "Details", "body": "**Oil** on canvas" }],
        "availability": { "status": "available", "price": "$500" }
    });
    let (status, created) =
        artist.post("/sites/acme/artworks", json!({ "slug": "sunflowers", "artwork": artwork, "collections": ["gallery"] })).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let (status, _) =
        artist.post("/sites/acme/artworks", json!({ "slug": "sunflowers", "artwork": artwork, "collections": [] })).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let gallery = |v: Value| v["products"].as_array().unwrap().iter().map(|p| p["slug"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let public = reqwest::get(format!("{}/api/v1/content/acme/collections/gallery", app.address)).await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(gallery(public), ["sunflowers", "old"], "new artworks go to the top of the gallery");

    let mut changed = artwork.clone();
    changed["title"] = json!("Sunflowers II");
    let (status, updated) =
        artist.put("/sites/acme/artworks/sunflowers", json!({ "artwork": changed, "collections": [] })).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["artwork"]["title"], "Sunflowers II");
    let public = reqwest::get(format!("{}/api/v1/content/acme/collections/gallery", app.address)).await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(gallery(public), ["old"]);

    assert_eq!(artist.delete("/sites/acme/artworks/sunflowers").await.0, StatusCode::NO_CONTENT);
    let gone = reqwest::get(format!("{}/api/v1/content/acme/products/sunflowers", app.address)).await.unwrap();
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn uploaded_and_used_images_can_be_picked_again() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;

    // An upload used on an artwork, and a static image another artwork already had.
    let (_, uploaded) = artist.upload("acme", PNG_1X1).await;
    let artwork = json!({
        "title": "Old", "category": "paint", "tabs": [],
        "images": [uploaded.clone(), { "url": "/static/old.jpg", "width": 4, "height": 3, "name": "old.jpg" }]
    });
    let (status, _) = artist.put("/sites/acme/artworks/old", json!({ "artwork": artwork, "collections": [] })).await;
    assert_eq!(status, StatusCode::OK);

    let (status, list) = artist.get("/sites/acme/media").await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let images = list["images"].as_array().unwrap();
    assert_eq!(images.len(), 2, "the upload is listed once, not again as an unused upload: {list}");
    assert_eq!(images[0]["url"], uploaded["url"]);
    assert_eq!(images[0]["usedIn"], json!(["Old"]));
    assert_eq!(images[1]["name"], "old.jpg");

    // Another site's uploads stay private.
    assert_eq!(artist.get("/sites/other/media").await.0, StatusCode::FORBIDDEN);
    let (_, other) = boss.get("/sites/other/media").await;
    assert_eq!(other["images"], json!([]));
}

#[actix_web::test]
async fn only_real_images_can_be_uploaded() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    for bad in [&b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>"[..], b"<html></html>"] {
        let (status, _) = boss.upload("acme", bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}

#[actix_web::test]
async fn uploads_go_to_r2_when_it_is_configured() {
    let app = spawn_app_with_r2().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;

    Mock::given(method("PUT"))
        .and(path_regex(r"^/test-bucket/acme/[0-9a-f]{64}\.png$"))
        .and(header("content-type", "image/png"))
        .and(header_exists("cache-control"))
        .and(header_exists("x-amz-date"))
        .and(header_exists("x-amz-content-sha256"))
        .and(header_exists("authorization"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&app.r2_server)
        .await;

    let (status, image) = boss.upload("acme", PNG_1X1).await;
    assert_eq!(status, StatusCode::CREATED, "{image}");
    let url = image["url"].as_str().unwrap();
    assert!(url.starts_with("https://images.test/acme/") && url.ends_with(".png"), "{url}");

    // Only a record is kept in the database, not the bytes.
    let (storage, has_bytes, size): (String, bool, i32) =
        sqlx::query_as("SELECT storage, bytes IS NOT NULL, size_bytes FROM media").fetch_one(&app.db_pool).await.unwrap();
    assert_eq!((storage.as_str(), has_bytes, size), ("r2", false, PNG_1X1.len() as i32));

    // The upload is signed for this bucket and access key.
    let requests = app.r2_server.received_requests().await.unwrap();
    let cache = requests[0].headers.get("cache-control").unwrap().to_str().unwrap();
    assert_eq!(cache, "public, max-age=31536000, immutable", "Cloudflare and browsers may cache it forever");
    let auth = requests[0].headers.get("authorization").unwrap().to_str().unwrap();
    assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=test-access-key/"), "{auth}");
    assert!(auth.contains("/auto/s3/aws4_request"), "{auth}");

    // R2 images can be used in artworks.
    let artwork = json!({ "title": "Sunflowers", "category": "paint", "images": [image], "tabs": [] });
    let (status, body) = boss.post("/sites/acme/artworks", json!({ "slug": "sunflowers", "artwork": artwork })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[actix_web::test]
async fn a_failed_r2_upload_is_reported_and_not_recorded() {
    let app = spawn_app_with_r2().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    Mock::given(method("PUT")).respond_with(ResponseTemplate::new(403)).mount(&app.r2_server).await;

    let (status, body) = boss.upload("acme", PNG_1X1).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["error"], "internal_error");
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM media").fetch_one(&app.db_pool).await.unwrap();
    assert_eq!(count, 0);
}

#[actix_web::test]
async fn admin_api_bootstrap_requires_the_admin_key() {
    let app = spawn_app().await;
    let response = reqwest::Client::new()
        .post(format!("{}/api/v1/admin/dashboard-users", app.address))
        .json(&json!({ "username": "boss", "role": "superadmin" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------- store (Stripe)

/// A fake Stripe that hands out fresh ids and records every call.
async fn mount_fake_stripe(app: &TestApp) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let counter = std::sync::Arc::new(AtomicUsize::new(0));
    let products = counter.clone();
    Mock::given(method("POST"))
        .and(path_regex(r"^/v1/products$"))
        .respond_with(move |_: &wiremock::Request| {
            let n = products.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(json!({ "id": format!("prod_{n}"), "default_price": format!("price_{n}") }))
        })
        .mount(&app.stripe_server)
        .await;
    let prices = counter.clone();
    Mock::given(method("POST"))
        .and(path_regex(r"^/v1/prices$"))
        .respond_with(move |_: &wiremock::Request| {
            let n = prices.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(json!({ "id": format!("price_new_{n}") }))
        })
        .mount(&app.stripe_server)
        .await;
    let links = counter.clone();
    Mock::given(method("POST"))
        .and(path_regex(r"^/v1/payment_links$"))
        .respond_with(move |_: &wiremock::Request| {
            let n = links.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200)
                .set_body_json(json!({ "id": format!("plink_{n}"), "url": format!("https://buy.stripe.com/test_{n}") }))
        })
        .mount(&app.stripe_server)
        .await;
    let rates = counter.clone();
    Mock::given(method("POST"))
        .and(path_regex(r"^/v1/shipping_rates$"))
        .respond_with(move |_: &wiremock::Request| {
            let n = rates.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200).set_body_json(json!({ "id": format!("shr_{n}") }))
        })
        .mount(&app.stripe_server)
        .await;
    Mock::given(method("POST"))
        .and(path_regex(r"^/v1/(products|prices|payment_links|shipping_rates)/[a-z_0-9]+$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "ok" })))
        .mount(&app.stripe_server)
        .await;
    let sessions = counter.clone();
    Mock::given(method("POST"))
        .and(path_regex(r"^/v1/checkout/sessions$"))
        .respond_with(move |_: &wiremock::Request| {
            let n = sessions.fetch_add(1, Ordering::SeqCst);
            ResponseTemplate::new(200)
                .set_body_json(json!({ "id": format!("cs_{n}"), "url": format!("https://checkout.stripe.com/c/pay/cs_{n}") }))
        })
        .mount(&app.stripe_server)
        .await;
}

async fn stripe_calls(app: &TestApp) -> Vec<(String, String)> {
    app.stripe_server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| (r.url.path().to_string(), String::from_utf8_lossy(&r.body).to_string()))
        .collect()
}

#[actix_web::test]
async fn artworks_can_be_added_to_updated_in_and_removed_from_the_store() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;

    let (status, settings) = artist
        .put(
            "/sites/acme/store",
            json!({ "printSizes": [{ "label": "8 x 10", "priceCents": 4000 }, { "label": "12 x 16", "priceCents": 8000 }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["stripeConfigured"], true);
    assert_eq!(settings["printSizes"][0]["id"], "8-x-10");

    // Add to store: both print sizes become Stripe products; the original is
    // inquiry-only (available, no price, nothing in Stripe).
    let (status, listed) = artist
        .put("/sites/acme/artworks/old/store", json!({ "originalAvailable": true, "printSizeIds": ["8-x-10", "12-x-16"] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["store"]["originalAvailable"], true);
    assert!(listed["store"]["original"].is_null(), "the original has no Stripe product");
    assert_eq!(listed["store"]["prints"].as_array().unwrap().len(), 2);
    let calls = stripe_calls(&app).await;
    assert_eq!(calls.iter().filter(|(p, _)| p == "/v1/products").count(), 2);
    assert!(calls[0].1.contains("default_price_data%5Bunit_amount%5D=4000"), "{}", calls[0].1);
    assert!(calls[0].1.contains("default_price_data%5Bcurrency%5D=cad"));
    let requests = app.stripe_server.received_requests().await.unwrap();
    let auth = requests[0].headers.get("authorization").unwrap().to_str().unwrap();
    assert_eq!(auth, "Bearer sk_test_acme", "each site uses its own Stripe key");

    // The website sees what's for sale (on the artwork and on gallery cards).
    let public = reqwest::get(format!("{}/api/v1/content/acme/products/old", app.address))
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(public["store"]["originalAvailable"], true);
    let gallery = reqwest::get(format!("{}/api/v1/content/acme/collections/gallery", app.address))
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(gallery["products"][0]["store"]["prints"][0]["priceCents"], 4000);

    // A new site price + drop a size + original sold: new price, the size archived.
    artist
        .put("/sites/acme/store", json!({ "printSizes": [{ "id": "8-x-10", "label": "8 x 10", "priceCents": 4500 }, { "id": "12-x-16", "label": "12 x 16", "priceCents": 8000 }] }))
        .await;
    let before = stripe_calls(&app).await.len();
    let (status, updated) =
        artist.put("/sites/acme/artworks/old/store", json!({ "originalAvailable": false, "printSizeIds": ["8-x-10"] })).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let calls = stripe_calls(&app).await[before..].to_vec();
    assert!(calls.iter().any(|(p, b)| p == "/v1/prices" && b.contains("unit_amount=4500")), "{calls:?}");
    assert!(calls.iter().any(|(p, b)| p.starts_with("/v1/prices/price_") && b == "active=false"), "old price archived");
    assert!(calls.iter().any(|(p, b)| p.starts_with("/v1/products/prod_") && b == "active=false"), "dropped size archived");
    assert_eq!(updated["store"]["originalAvailable"], false);
    let prints = updated["store"]["prints"].as_array().unwrap();
    assert_eq!(prints.iter().filter(|p| p["active"] == true).count(), 1);

    // Remove from store: everything archived, nothing deleted.
    let (status, removed) = artist.delete("/sites/acme/artworks/old/store").await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(removed["store"]["originalAvailable"], false);
    assert!(removed["store"]["prints"].as_array().unwrap().iter().all(|p| p["active"] == false));

    // Store settings can't be changed through the text editor.
    let (_, site) = artist.get("/sites/acme/documents/site/main").await;
    let mut data = site["data"].clone();
    data["store"]["printSizes"][0]["label"] = json!("Huge");
    let (status, _) = artist.put("/sites/acme/documents/site/main", json!({ "data": data, "baseVersion": site["version"] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[actix_web::test]
async fn sites_without_a_stripe_key_can_offer_the_original_but_not_prints() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let (_, settings) = boss.get("/sites/other/store").await;
    assert_eq!(settings["stripeConfigured"], false);
    // The original is inquiry-only, so it needs no Stripe.
    let (status, body) = boss.put("/sites/other/artworks/old/store", json!({ "originalAvailable": true })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["store"]["originalAvailable"], true);
    // Prints do.
    boss.put("/sites/other/store", json!({ "printSizes": [{ "label": "8 x 10", "priceCents": 4000 }] })).await;
    let (status, body) =
        boss.put("/sites/other/artworks/old/store", json!({ "originalAvailable": true, "printSizeIds": ["8-x-10"] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["message"].as_str().unwrap().contains("Stripe isn't set up"));
    assert!(app.stripe_server.received_requests().await.unwrap().is_empty());
}

#[actix_web::test]
async fn bad_requests_are_refused_before_stripe_is_called() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    for body in [
        json!({ "originalPriceCents": 10 }),
        json!({ "originalAvailable": true, "printSizeIds": ["nope"] }),
    ] {
        let (status, _) = boss.put("/sites/acme/artworks/old/store", body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert!(app.stripe_server.received_requests().await.unwrap().is_empty());
}

#[actix_web::test]
async fn a_stripe_failure_is_reported_clearly() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({ "error": { "message": "Invalid API Key provided" } })))
        .mount(&app.stripe_server)
        .await;
    let boss = superadmin(&app).await;
    boss.put("/sites/acme/store", json!({ "printSizes": [{ "label": "8 x 10", "priceCents": 4000 }] })).await;
    let (status, body) = boss.put("/sites/acme/artworks/old/store", json!({ "printSizeIds": ["8-x-10"] })).await;
    assert_eq!(status, StatusCode::FAILED_DEPENDENCY);
    assert!(body["message"].as_str().unwrap().contains("Invalid API Key provided"), "{body}");
}

// ---------------------------------------------------------------- mailing list

#[actix_web::test]
async fn editors_see_and_manage_their_own_mailing_list() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    for (site, email) in [("acme", "fan@example.com"), ("acme", "second@example.com"), ("other", "elsewhere@example.com")] {
        let response = reqwest::Client::new()
            .post(format!("{}/api/v1/mailing-list/{site}/subscribers", app.address))
            .json(&json!({ "email": email }))
            .send()
            .await
            .unwrap();
        assert!(response.status().is_success());
    }
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;

    let (status, list) = artist.get("/sites/acme/mailing-list").await;
    assert_eq!(status, StatusCode::OK);
    let emails: Vec<&str> = list["subscribers"].as_array().unwrap().iter().map(|s| s["email"].as_str().unwrap()).collect();
    assert_eq!(emails.len(), 2);
    assert!(emails.contains(&"fan@example.com") && !emails.contains(&"elsewhere@example.com"));
    assert_eq!(artist.get("/sites/other/mailing-list").await.0, StatusCode::FORBIDDEN);

    let (status, _) = artist.post("/sites/acme/mailing-list/remove", json!({ "email": "FAN@example.com" })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = artist.get("/sites/acme/mailing-list").await;
    assert_eq!(list["subscribers"].as_array().unwrap().len(), 1);
}

#[actix_web::test]
async fn an_existing_list_can_be_added_from_the_dashboard() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    artist.post("/sites/acme/mailing-list/add", json!({ "emails": ["old@example.com"] })).await;

    let (status, body) = artist
        .post(
            "/sites/acme/mailing-list/add",
            json!({ "emails": [" New@Example.com ", "new@example.com", "old@example.com", "not-an-email", ""] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "added": 1, "alreadySubscribed": 1, "invalid": ["not-an-email"] }));
    let (_, list) = artist.get("/sites/acme/mailing-list").await;
    let emails: Vec<&str> = list["subscribers"].as_array().unwrap().iter().map(|s| s["email"].as_str().unwrap()).collect();
    assert_eq!(emails.len(), 2);
    assert!(emails.contains(&"new@example.com"));

    // Only into your own site.
    let (status, _) = artist.post("/sites/other/mailing-list/add", json!({ "emails": ["x@example.com"] })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}


#[actix_web::test]
async fn list_emails_go_to_each_subscriber_with_their_own_unsubscribe_link() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    artist.post("/sites/acme/mailing-list/add", json!({ "emails": ["a@example.com", "b@example.com"] })).await;
    Mock::given(method("POST"))
        .and(path("/emails/batch"))
        .and(header("Authorization", "Bearer test-resend-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [] })))
        .mount(&app.email_server)
        .await;
    let campaign = json!({
        "subject": "New print: Sunflowers",
        "heading": "Sunflowers",
        "body": "Only **15** copies.",
        "button": { "label": "Shop the drop", "url": "https://acme.test/prints/sunflowers" }
    });

    let (status, preview) = artist.post("/sites/acme/mailing-list/campaigns/preview", json!({ "campaign": campaign })).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["recipients"], 2);
    assert_eq!(preview["testRecipient"], "artist@example.com");
    assert!(preview["html"].as_str().unwrap().contains("<strong>15</strong>"));
    let (status, _) = artist.post("/sites/other/mailing-list/campaigns/send", json!({ "campaign": campaign })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A test goes only to the editor.
    let (status, body) = artist.post("/sites/acme/mailing-list/campaigns/test", json!({ "campaign": campaign })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["to"], "artist@example.com");

    let (status, body) = artist.post("/sites/acme/mailing-list/campaigns/send", json!({ "campaign": campaign })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!((body["recipients"].as_i64(), body["failed"].as_i64()), (Some(2), Some(0)));
    // A double click doesn't send it twice.
    let (status, _) = artist.post("/sites/acme/mailing-list/campaigns/send", json!({ "campaign": campaign })).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let batches: Vec<Value> = app
        .email_server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path() == "/emails/batch")
        .map(|r| serde_json::from_slice(&r.body).unwrap())
        .collect();
    assert_eq!(batches.len(), 2, "the test, then the list");
    assert_eq!(batches[0][0]["to"], json!(["artist@example.com"]));
    assert_eq!(batches[0][0]["subject"], "[Test] New print: Sunflowers");
    let list = batches[1].as_array().unwrap();
    assert_eq!(list.len(), 2);
    let mut links = Vec::new();
    for email in list {
        assert_eq!(email["to"].as_array().unwrap().len(), 1, "nobody sees anyone else's address");
        assert_eq!(email["from"], "acme art <onboarding@resend.dev>");
        let header = email["headers"]["List-Unsubscribe"].as_str().unwrap();
        let link = header.trim_start_matches('<').trim_end_matches('>').to_string();
        assert!(email["html"].as_str().unwrap().contains(&link), "the footer has the same link");
        assert_eq!(email["headers"]["List-Unsubscribe-Post"], "List-Unsubscribe=One-Click");
        links.push((email["to"][0].as_str().unwrap().to_string(), link));
    }
    assert_ne!(links[0].1, links[1].1, "each subscriber has their own link");

    // Opening the link asks first; the button (or one click from the inbox) unsubscribes.
    let (who, link) = &links[0];
    let page = reqwest::get(link).await.unwrap().text().await.unwrap();
    assert!(page.contains("Unsubscribe?"));
    let (_, list) = artist.get("/sites/acme/mailing-list").await;
    assert_eq!(list["subscribers"].as_array().unwrap().len(), 2, "opening the page alone changes nothing");
    let done = reqwest::Client::new().post(link).body("List-Unsubscribe=One-Click").send().await.unwrap();
    assert_eq!(done.status(), StatusCode::OK);
    assert!(done.text().await.unwrap().contains("unsubscribed"));
    let (_, list) = artist.get("/sites/acme/mailing-list").await;
    let left: Vec<&str> = list["subscribers"].as_array().unwrap().iter().map(|s| s["email"].as_str().unwrap()).collect();
    assert_eq!(left.len(), 1);
    assert!(!left.contains(&who.as_str()));

    let (_, history) = artist.get("/sites/acme/mailing-list/campaigns").await;
    assert_eq!(history["campaigns"][0]["subject"], "New print: Sunflowers");
    assert_eq!(history["campaigns"][0]["recipients"], 2);
    assert_eq!(history["campaigns"][0]["sentBy"], "artist");
}

#[actix_web::test]
async fn a_list_email_needs_a_subject_and_safe_links() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    artist.post("/sites/acme/mailing-list/add", json!({ "emails": ["a@example.com"] })).await;
    for campaign in [
        json!({ "subject": " ", "body": "Hi" }),
        json!({ "subject": "Hi", "body": "Hi", "button": { "label": "Go", "url": "javascript:alert(1)" } }),
        // The site has no web address, so a site path can't be made absolute.
        json!({ "subject": "Hi", "body": "Hi", "image": { "url": "/media/a.jpg" } }),
    ] {
        let (status, body) = artist.post("/sites/acme/mailing-list/campaigns/send", json!({ "campaign": campaign })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert!(app.email_server.received_requests().await.unwrap_or_default().iter().all(|r| r.url.path() != "/emails/batch"));
}

// ---------------------------------------------------------------- prints


#[actix_web::test]
async fn a_painting_can_have_a_default_print_and_limited_editions_come_first() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let small_open = json!({ "painting": "old", "title": "Open Edition", "size": { "width": 8, "height": 10 }, "priceCents": 4000 });
    let big_limited =
        json!({ "painting": "old", "title": "Archival Limited Edition", "size": { "width": 24, "height": 36 }, "editionSize": 15, "priceCents": 18000 });
    for (slug, print) in [("old-open", small_open), ("old-limited", big_limited)] {
        let (status, body) = artist.post("/sites/acme/prints", json!({ "slug": slug, "print": print })).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let get = |path: String| async move { reqwest::get(path).await.unwrap().json::<Value>().await.unwrap() };
    let product = || get(format!("{}/api/v1/content/acme/products/old", app.address));
    let slugs = |list: &Value| list.as_array().unwrap().iter().map(|p| p["slug"].as_str().unwrap().to_string()).collect::<Vec<_>>();

    // Limited editions first, even though bigger.
    let painting = product().await;
    assert_eq!(slugs(&painting["prints"]), ["old-limited", "old-open"]);
    assert!(painting.get("defaultPrint").is_none());
    let print_page = get(format!("{}/api/v1/content/acme/prints/old-open", app.address)).await;
    assert_eq!(slugs(&print_page["options"]), ["old-limited", "old-open"]);
    assert_eq!(slugs(&get(format!("{}/api/v1/content/acme/prints", app.address)).await), ["old-limited", "old-open"]);

    let (status, body) = artist.put("/sites/acme/artworks/old/default-print", json!({ "print": "old-open" })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(product().await["defaultPrint"], "old-open");
    // The default print now comes first everywhere.
    assert_eq!(slugs(&product().await["prints"]), ["old-open", "old-limited"]);
    let print_page = get(format!("{}/api/v1/content/acme/prints/old-limited", app.address)).await;
    assert_eq!(slugs(&print_page["options"]), ["old-open", "old-limited"]);
    assert_eq!(slugs(&get(format!("{}/api/v1/content/acme/prints", app.address)).await), ["old-open", "old-limited"]);
    // Saving the artwork keeps it.
    let (_, list) = artist.get("/sites/acme/artworks").await;
    assert_eq!(list["artworks"].as_array().unwrap().iter().find(|a| a["slug"] == "old").unwrap()["defaultPrint"], "old-open");

    // Only this painting's prints, only your own site.
    let (status, _) = artist.put("/sites/acme/artworks/old/default-print", json!({ "print": "nope" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = artist.put("/sites/other/artworks/old/default-print", json!({ "print": null })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Back to automatic.
    let (status, _) = artist.put("/sites/acme/artworks/old/default-print", json!({ "print": null })).await;
    assert_eq!(status, StatusCode::OK);
    assert!(product().await.get("defaultPrint").is_none());
}

#[actix_web::test]
async fn prints_are_their_own_listings_linked_to_a_painting() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let print = json!({
        "painting": "old", "title": "Archival Limited Edition",
        "size": { "width": 24, "height": 36 }, "editionSize": 15, "priceCents": 18000
    });

    // It must be of one of the site's paintings.
    let mut orphan = print.clone();
    orphan["painting"] = json!("nope");
    let (status, _) = artist.post("/sites/acme/prints", json!({ "slug": "x", "print": orphan })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(app.stripe_server.received_requests().await.unwrap().is_empty());

    // Creating it makes a Stripe product and a payment link limited to the edition.
    let (status, created) = artist.post("/sites/acme/prints", json!({ "slug": "old-archival", "print": print })).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["print"]["stripe"]["active"], true);
    let calls = stripe_calls(&app).await;
    let product = calls.iter().find(|(p, _)| p == "/v1/products").unwrap();
    assert!(product.1.contains("name=Old+%7C+Archival+Limited+Edition+24+x+36"), "{}", product.1);
    assert!(product.1.contains("unit_amount%5D=18000"), "{}", product.1);
    let link = calls.iter().find(|(p, _)| p == "/v1/payment_links").unwrap();
    assert!(link.1.contains("restrictions%5Bcompleted_sessions%5D%5Blimit%5D=15"), "{}", link.1);
    assert!(link.1.contains("shipping_address_collection"), "{}", link.1);
    let (status, _) = artist.post("/sites/acme/prints", json!({ "slug": "old-archival", "print": print })).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // The website lists it (with its painting and Buy link, no Stripe ids) and the painting links to it.
    let get = |path: String| async move { reqwest::get(path).await.unwrap().json::<Value>().await.unwrap() };
    let listed = get(format!("{}/api/v1/content/acme/prints", app.address)).await;
    assert_eq!(listed[0]["name"], "Old | Archival Limited Edition 24 x 36");
    assert_eq!(listed[0]["buyUrl"], "https://buy.stripe.com/test_1");
    assert_eq!(listed[0]["artwork"]["slug"], "old");
    assert!(listed[0].get("stripe").is_none());
    let painting = get(format!("{}/api/v1/content/acme/products/old", app.address)).await;
    assert_eq!(painting["prints"], json!([{ "slug": "old-archival", "title": "Archival Limited Edition", "size": { "width": 24.0, "height": 36.0, "unit": "in" }, "sizeLabel": "24 x 36", "editionSize": 15 }]));

    // A new price needs a new payment link; the old one is switched off.
    let mut dearer = print.clone();
    dearer["priceCents"] = json!(20000);
    let before = stripe_calls(&app).await.len();
    let (status, updated) = artist.put("/sites/acme/prints/old-archival", json!({ "print": dearer })).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let calls = stripe_calls(&app).await[before..].to_vec();
    assert!(calls.iter().any(|(p, b)| p == "/v1/prices" && b.contains("unit_amount=20000")), "{calls:?}");
    assert!(calls.iter().any(|(p, b)| p == "/v1/payment_links/plink_1" && b == "active=false"), "{calls:?}");
    assert_ne!(updated["print"]["stripe"]["paymentLinkUrl"], "https://buy.stripe.com/test_1");

    // Off sale: gone from the website, link and product switched off.
    let mut off = dearer.clone();
    off["forSale"] = json!(false);
    let (status, _) = artist.put("/sites/acme/prints/old-archival", json!({ "print": off })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(get(format!("{}/api/v1/content/acme/prints", app.address)).await, json!([]));
    assert_eq!(get(format!("{}/api/v1/content/acme/products/old", app.address)).await["prints"], json!([]));

    // Other sites' prints are off limits, and prints aren't editable as raw documents.
    assert_eq!(artist.get("/sites/other/prints").await.0, StatusCode::FORBIDDEN);
    let (_, doc) = artist.get("/sites/acme/documents/print/old-archival").await;
    let (status, _) = artist.put("/sites/acme/documents/print/old-archival", json!({ "data": doc["data"], "baseVersion": doc["version"] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = artist.delete("/sites/acme/prints/old-archival").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = artist.get("/sites/acme/prints").await;
    assert_eq!(list["prints"], json!([]));
}

#[actix_web::test]
async fn prints_can_be_saved_without_stripe_and_offer_inquiry() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let print = json!({ "painting": "old", "title": "Open Edition", "size": { "width": 8, "height": 10 }, "priceCents": 3000 });
    let (status, created) = boss.post("/sites/other/prints", json!({ "slug": "old-open", "print": print })).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert!(created["note"].as_str().unwrap().contains("Stripe isn't connected"));
    let listed = reqwest::get(format!("{}/api/v1/content/other/prints", app.address)).await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(listed[0]["name"], "Old | Open Edition 8 x 10");
    assert!(listed[0].get("buyUrl").is_none(), "no checkout without Stripe");
    assert!(app.stripe_server.received_requests().await.unwrap().is_empty());
}

#[actix_web::test]
async fn print_size_names_and_rates_are_checked() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let (status, _) = boss.put("/sites/acme/store", json!({ "printSizes": [{ "label": "Original", "priceCents": 4000 }] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "that name is reserved for the original-size print");
    for rate in [json!(0), json!(-1), json!(500)] {
        let (status, _) = boss.put("/sites/acme/store", json!({ "printSizes": [], "originalSizeRate": rate })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{rate}");
    }
    let (_, settings) = boss.get("/sites/acme/store").await;
    assert_eq!(settings["originalSizeRate"], 0.2, "defaults when the site hasn't set one");
}

// ---------------------------------------------------------------- shipping + orders

/// The acme site with a web address and an email recipient for order notifications.
async fn seed_shop(app: &TestApp) {
    seed_sites(app).await;
    admin_put(
        app,
        "/tenants/acme/documents/site/main",
        json!({ "$type": "site", "name": "acme art", "url": "https://acme.test", "currency": "CAD",
                "integrations": { "email": { "recipient": "artist@acme.test", "fromName": "Acme website" } } }),
    )
    .await;
}

/// POST a webhook event the way Stripe does (signed with the site's secret unless `secret` overrides it).
async fn deliver(app: &TestApp, site: &str, event: &Value, secret: &str) -> StatusCode {
    let body = event.to_string();
    reqwest::Client::new()
        .post(format!("{}/api/v1/stripe/{site}/webhook", app.address))
        .header("Stripe-Signature", common::stripe_signature(&body, secret))
        .header("Content-Type", "application/json")
        .body(body)
        .send()
        .await
        .unwrap()
        .status()
}

fn paid_checkout(session_id: &str, payment_link: &str) -> Value {
    json!({
        "type": "checkout.session.completed",
        "data": { "object": {
            "id": session_id, "payment_status": "paid", "payment_link": payment_link,
            "amount_total": 19500, "currency": "cad", "total_details": { "amount_shipping": 1500 },
            "customer_details": { "name": "Ana Buyer", "email": "ana@example.com" },
            "collected_information": { "shipping_details": { "name": "Ana Buyer", "address": {
                "line1": "1 Main St", "city": "Vancouver", "state": "BC", "postal_code": "V5V 1A1", "country": "CA" } } }
        } }
    })
}

#[actix_web::test]
async fn shipping_and_the_thank_you_page_are_on_every_payment_link() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let print = json!({ "painting": "old", "title": "Open Edition", "size": { "width": 8, "height": 10 }, "priceCents": 3000 });
    let (status, created) = artist.post("/sites/acme/prints", json!({ "slug": "old-open", "print": print })).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let first_link = created["print"]["stripe"]["paymentLinkId"].clone();
    let link = stripe_calls(&app).await.into_iter().find(|(p, _)| p == "/v1/payment_links").unwrap();
    assert!(link.1.contains("after_completion%5Btype%5D=redirect"), "{}", link.1);
    assert!(link.1.contains("https%3A%2F%2Facme.test%2Forder-complete%3Fsession_id%3D%7BCHECKOUT_SESSION_ID%7D"), "{}", link.1);
    assert!(!link.1.contains("shipping_options"), "no shipping charge yet: {}", link.1);

    // Setting shipping options makes a Stripe rate for each and remakes the print's link with all of them.
    let options = json!([
        { "label": "Canadian shipping", "amountCents": 2000 },
        { "label": "Hand delivery (Lower Mainland)", "amountCents": 4000 },
        { "label": "Free local pickup", "amountCents": 0, "description": "From the studio in Mount Pleasant." },
    ]);
    let (status, saved) = artist.put("/sites/acme/shipping", json!({ "shipping": options })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["updated"], 1);
    assert_eq!(saved["shipping"], options);
    let calls = stripe_calls(&app).await;
    let rates: Vec<&(String, String)> = calls.iter().filter(|(p, _)| p == "/v1/shipping_rates").collect();
    assert_eq!(rates.len(), 3, "{rates:?}");
    assert!(rates[0].1.contains("fixed_amount%5Bamount%5D=2000") && rates[0].1.contains("display_name=Canadian+shipping"), "{}", rates[0].1);
    assert!(rates[2].1.contains("fixed_amount%5Bamount%5D=0"), "{}", rates[2].1);
    let newest_link = calls.iter().filter(|(p, _)| p == "/v1/payment_links").last().unwrap();
    for i in 0..3 {
        assert!(newest_link.1.contains(&format!("shipping_options%5B{i}%5D%5Bshipping_rate%5D=shr_")), "{}", newest_link.1);
    }
    let (_, list) = artist.get("/sites/acme/prints").await;
    assert_eq!(list["shipping"], options);
    assert_ne!(list["prints"][0]["stripe"]["paymentLinkId"], first_link);

    // Saving the same options again changes nothing in Stripe.
    let before = stripe_calls(&app).await.len();
    artist.put("/sites/acme/shipping", json!({ "shipping": options })).await;
    let calls = stripe_calls(&app).await[before..].to_vec();
    assert!(!calls.iter().any(|(p, _)| p == "/v1/shipping_rates" || p == "/v1/payment_links"), "{calls:?}");

    // A description isn't in Stripe: changing one only saves it.
    let before = stripe_calls(&app).await.len();
    let mut described = options.clone();
    described[2]["description"] = json!("From the studio. We'll email you to arrange a time.");
    let (status, saved) = artist.put("/sites/acme/shipping", json!({ "shipping": described })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["shipping"], described);
    let calls = stripe_calls(&app).await[before..].to_vec();
    assert!(!calls.iter().any(|(p, _)| p == "/v1/shipping_rates" || p == "/v1/payment_links"), "{calls:?}");
    let long = json!([{ "label": "Pickup", "amountCents": 0, "description": "x".repeat(501) }]);
    assert_eq!(artist.put("/sites/acme/shipping", json!({ "shipping": long })).await.0, StatusCode::BAD_REQUEST);

    // Changing one price makes one new rate, archives the old one, and keeps the others.
    let before = stripe_calls(&app).await.len();
    let mut cheaper = options.clone();
    cheaper[1]["amountCents"] = json!(3000);
    let (status, _) = artist.put("/sites/acme/shipping", json!({ "shipping": cheaper })).await;
    assert_eq!(status, StatusCode::OK);
    let calls = stripe_calls(&app).await[before..].to_vec();
    assert_eq!(calls.iter().filter(|(p, _)| p == "/v1/shipping_rates").count(), 1, "{calls:?}");
    assert_eq!(calls.iter().filter(|(p, b)| p.starts_with("/v1/shipping_rates/") && b == "active=false").count(), 1, "{calls:?}");

    // Bad amounts, duplicate names and too many options are refused.
    let (status, _) = artist.put("/sites/acme/shipping", json!({ "shipping": [{ "label": "Shipping", "amountCents": -1 }] })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let twice = json!([{ "label": "Pickup", "amountCents": 0 }, { "label": "pickup", "amountCents": 0 }]);
    assert_eq!(artist.put("/sites/acme/shipping", json!({ "shipping": twice })).await.0, StatusCode::BAD_REQUEST);
    let six: Vec<Value> = (0..6).map(|i| json!({ "label": format!("Option {i}"), "amountCents": i })).collect();
    assert_eq!(artist.put("/sites/acme/shipping", json!({ "shipping": six })).await.0, StatusCode::BAD_REQUEST);
    // No options = no shipping charge.
    let (status, saved) = artist.put("/sites/acme/shipping", json!({ "shipping": [] })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["shipping"], json!([]));
    // Another site's shipping is off limits.
    let (status, _) = artist.put("/sites/other/shipping", json!({ "shipping": [] })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// POST the print page's Purchase request the way a website does.
async fn start_checkout(app: &TestApp, slug: &str, quantity: u32) -> (StatusCode, Value) {
    let response = reqwest::Client::new()
        .post(format!("{}/api/v1/checkout/acme/prints/{slug}", app.address))
        .json(&json!({ "quantity": quantity }))
        .send()
        .await
        .unwrap();
    let status = response.status();
    (status, response.json().await.unwrap_or(Value::Null))
}

#[actix_web::test]
async fn the_print_page_buys_several_copies_and_counts_them_against_the_edition() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let print = json!({ "painting": "old", "title": "Archival", "size": { "width": 24, "height": 36 }, "editionSize": 3, "priceCents": 18000 });
    let (status, created) = artist.post("/sites/acme/prints", json!({ "slug": "old-big", "print": print })).await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let small = json!({ "painting": "old", "title": "Archival", "size": { "width": 8, "height": 10 }, "priceCents": 4000, "comingSoon": true });
    let (status, _) = artist.post("/sites/acme/prints", json!({ "slug": "old-small", "print": small })).await;
    assert_eq!(status, StatusCode::CREATED);
    let options = json!([{ "label": "Canadian shipping", "amountCents": 2000 }, { "label": "Free local pickup", "amountCents": 0 }]);
    assert_eq!(artist.put("/sites/acme/shipping", json!({ "shipping": options })).await.0, StatusCode::OK);
    let (site,): (Value,) = sqlx::query_as("SELECT data FROM documents WHERE tenant_id = 'acme' AND doc_type = 'site'")
        .fetch_one(&app.db_pool)
        .await
        .unwrap();
    let pickup_rate = site["store"]["shippingOptions"][1]["stripe"]["rateId"].as_str().unwrap().to_string();

    // The print page knows its sizes (smallest first), whether it can be bought, and how many copies.
    let get_print = |slug: &'static str| {
        let url = format!("{}/api/v1/content/acme/prints/{slug}", app.address);
        async move { reqwest::get(url).await.unwrap().json::<Value>().await.unwrap() }
    };
    let page = get_print("old-big").await;
    assert_eq!(page["purchasable"], true);
    assert_eq!(page["maxQuantity"], 3);
    let sizes: Vec<&str> = page["options"].as_array().unwrap().iter().map(|o| o["sizeLabel"].as_str().unwrap()).collect();
    assert_eq!(sizes, ["24 x 36", "8 x 10"], "the limited edition first");
    assert_eq!(page["options"][1]["comingSoon"], true);
    assert_eq!(page["options"][0]["editionSize"], 3);

    // More than are left is refused; two copies start a Stripe checkout for two.
    assert_eq!(start_checkout(&app, "old-big", 4).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(start_checkout(&app, "old-big", 0).await.0, StatusCode::BAD_REQUEST);
    let (status, body) = start_checkout(&app, "old-big", 2).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["url"].as_str().unwrap().starts_with("https://checkout.stripe.com/"), "{body}");
    let session = stripe_calls(&app).await.into_iter().find(|(p, _)| p == "/v1/checkout/sessions").unwrap().1;
    for expected in [
        "line_items%5B0%5D%5Bquantity%5D=2",
        "metadata%5Bprint%5D=old-big",
        "metadata%5Bquantity%5D=2",
        "cancel_url=https%3A%2F%2Facme.test%2Fprints%2Fold-big",
        "shipping_address_collection",
        // Both shipping options, in order.
        "shipping_options%5B0%5D%5Bshipping_rate%5D=shr_",
        "shipping_options%5B1%5D%5Bshipping_rate%5D=shr_",
        // Dressed like the site.
        "branding_settings%5Bbackground_color%5D=%23EDEDED",
        "branding_settings%5Bbutton_color%5D=%23000000",
        "branding_settings%5Bfont_family%5D=lora",
        "branding_settings%5Bdisplay_name%5D=acme+art",
    ] {
        assert!(session.contains(expected), "{expected} missing from {session}");
    }

    // Those two copies are held while that checkout is open (it closes unpaid after 30 minutes).
    assert!(session.contains("expires_at="), "{session}");
    let hold_of = |form: &str| form.split("metadata%5Breservation%5D=").nth(1).unwrap().split('&').next().unwrap().to_string();
    let first_hold = hold_of(&session);
    assert_eq!(start_checkout(&app, "old-big", 2).await.0, StatusCode::BAD_REQUEST, "only 1 left to hold");
    assert_eq!(start_checkout(&app, "old-big", 1).await.0, StatusCode::OK);
    let (status, body) = start_checkout(&app, "old-big", 1).await;
    assert_eq!(status, StatusCode::CONFLICT, "every copy is sold or held: {body}");
    assert!(body["message"].as_str().unwrap().contains("other buyers"), "{body}");
    // The second checkout closes unpaid: its copy is free again.
    let sessions: Vec<String> =
        stripe_calls(&app).await.into_iter().filter(|(p, _)| p == "/v1/checkout/sessions").map(|(_, form)| form).collect();
    assert_eq!(sessions.len(), 2, "the refused one never reached Stripe");
    let expired = json!({ "type": "checkout.session.expired", "data": { "object": {
        "id": "cs_gone", "payment_status": "unpaid", "metadata": { "reservation": hold_of(&sessions[1]) } } } });
    assert_eq!(deliver(&app, "acme", &expired, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    let (held,): (i64,) = sqlx::query_as("SELECT COALESCE(SUM(quantity), 0)::BIGINT FROM print_reservations").fetch_one(&app.db_pool).await.unwrap();
    assert_eq!(held, 2, "only the first checkout still holds copies");

    // A coming-soon print can't be bought yet.
    assert_eq!(start_checkout(&app, "old-small", 1).await.0, StatusCode::CONFLICT);

    // Paid: recorded as two copies, leaving one.
    let mut paid = paid_checkout("cs_multi", "");
    paid["data"]["object"]["payment_link"] = Value::Null;
    paid["data"]["object"]["metadata"] = json!({ "tenant": "acme", "print": "old-big", "quantity": "2", "reservation": first_hold });
    paid["data"]["object"]["shipping_cost"] = json!({ "shipping_rate": pickup_rate });
    assert_eq!(deliver(&app, "acme", &paid, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    assert_eq!(orders["orders"][0]["quantity"], 2);
    assert_eq!(orders["orders"][0]["shippingMethod"], "Free local pickup");
    assert_eq!(orders["orders"][0]["printSlug"], "old-big");
    assert_eq!(get_print("old-big").await["maxQuantity"], 1);
    let (held,): (i64,) = sqlx::query_as("SELECT COALESCE(SUM(quantity), 0)::BIGINT FROM print_reservations").fetch_one(&app.db_pool).await.unwrap();
    assert_eq!(held, 0, "paid: the order counts instead of the hold");
    assert_eq!(start_checkout(&app, "old-big", 2).await.0, StatusCode::BAD_REQUEST);

    // The thank-you page reads the order back from Stripe: the print, copies and totals.
    let mut session = paid["data"]["object"].clone();
    session["amount_subtotal"] = json!(18000);
    Mock::given(method("GET"))
        .and(path("/v1/checkout/sessions/cs_multi"))
        .respond_with(ResponseTemplate::new(200).set_body_json(session))
        .mount(&app.stripe_server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/checkout/sessions/cs_nope"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({ "error": { "message": "No such checkout.session" } })))
        .mount(&app.stripe_server)
        .await;
    let order = |id: &'static str| {
        let url = format!("{}/api/v1/checkout/acme/sessions/{id}", app.address);
        async move {
            let response = reqwest::get(url).await.unwrap();
            (response.status(), response.json::<Value>().await.unwrap_or(Value::Null))
        }
    };
    let (status, confirmation) = order("cs_multi").await;
    assert_eq!(status, StatusCode::OK, "{confirmation}");
    assert_eq!(confirmation["reference"], "CS_MULTI");
    assert_eq!(confirmation["paid"], true);
    assert_eq!(confirmation["print"]["slug"], "old-big");
    assert_eq!(confirmation["print"]["name"], "Old | Archival 24 x 36");
    assert_eq!(confirmation["quantity"], 2);
    assert_eq!(confirmation["totalCents"], 19500);
    assert_eq!(confirmation["shippingCents"], 1500);
    assert_eq!(confirmation["shippingMethod"], "Free local pickup");
    assert_eq!(confirmation["email"], "ana@example.com");
    assert_eq!(confirmation["shipTo"]["city"], "Vancouver");
    assert_eq!(order("cs_nope").await.0, StatusCode::NOT_FOUND);
    assert_eq!(order("not-a-session").await.0, StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn buyers_can_say_how_they_heard_about_the_site() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    let client = reqwest::Client::new();
    let url = format!("{}/api/v1/survey/acme", app.address);

    let survey: Value = client.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(survey["question"], "How did you hear about us?");
    assert!(survey["options"].as_array().unwrap().contains(&json!("Instagram")));

    let answer = |body: Value| client.post(&url).json(&body).send();
    assert_eq!(answer(json!({ "source": "Instagram", "sessionId": "cs_test_1" })).await.unwrap().status(), StatusCode::NO_CONTENT);
    // A second click for the same order replaces the first; answers without an order are kept.
    assert_eq!(answer(json!({ "source": "Google", "sessionId": "cs_test_1" })).await.unwrap().status(), StatusCode::NO_CONTENT);
    assert_eq!(answer(json!({ "source": "Google" })).await.unwrap().status(), StatusCode::NO_CONTENT);
    // Only the listed answers, and only real checkout ids.
    assert_eq!(answer(json!({ "source": "Myspace" })).await.unwrap().status(), StatusCode::BAD_REQUEST);
    assert_eq!(answer(json!({ "source": "Google", "sessionId": "x'; drop" })).await.unwrap().status(), StatusCode::BAD_REQUEST);

    let rows: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT source, stripe_session_id FROM survey_responses WHERE tenant_id = 'acme' ORDER BY stripe_session_id NULLS LAST")
            .fetch_all(&app.db_pool)
            .await
            .unwrap();
    assert_eq!(rows, [("Google".to_string(), Some("cs_test_1".to_string())), ("Google".to_string(), None)]);
}

#[actix_web::test]
async fn a_paid_checkout_is_recorded_once_emailed_and_sells_out_the_edition() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    Mock::given(method("POST"))
        .and(path("/emails"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "email-1" })))
        .expect(1)
        .mount(&app.email_server)
        .await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let print = json!({ "painting": "old", "title": "Archival", "size": { "width": 24, "height": 36 }, "editionSize": 1, "priceCents": 18000 });
    let (_, created) = artist.post("/sites/acme/prints", json!({ "slug": "old-archival", "print": print })).await;
    let link = created["print"]["stripe"]["paymentLinkId"].as_str().unwrap().to_string();

    // Unsigned or wrongly signed deliveries are refused and change nothing.
    let event = paid_checkout("cs_test_1", &link);
    assert_eq!(deliver(&app, "acme", &event, "whsec_wrong").await, StatusCode::BAD_REQUEST);
    // A site without a webhook secret can't receive them at all.
    assert_eq!(deliver(&app, "other", &event, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::BAD_REQUEST);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    assert_eq!(orders["orders"], json!([]));
    assert_eq!(orders["connected"], true);

    // The real delivery is recorded; Stripe retrying it doesn't make a second order or email.
    assert_eq!(deliver(&app, "acme", &event, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    assert_eq!(deliver(&app, "acme", &event, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    let list = orders["orders"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["printName"], "Old | Archival 24 x 36");
    assert_eq!(list[0]["printSlug"], "old-archival");
    assert_eq!(list[0]["amountTotalCents"], 19500);
    assert_eq!(list[0]["shippingCents"], 1500);
    assert_eq!(list[0]["customerEmail"], "ana@example.com");
    assert_eq!(list[0]["shippingAddress"]["city"], "Vancouver");
    assert_eq!(list[0]["shippedAt"], Value::Null);

    // The artist was emailed the buyer and address, with replies going to the buyer.
    let emails = app.email_server.received_requests().await.unwrap();
    let email: Value = serde_json::from_slice(&emails[0].body).unwrap();
    assert!(email["to"].to_string().contains("artist@acme.test"), "{email}");
    assert!(email["reply_to"].to_string().contains("ana@example.com"), "{email}");
    let text = email["text"].as_str().unwrap_or_default();
    assert!(text.contains("Old | Archival 24 x 36") && text.contains("1 Main St") && text.contains("$195.00 CAD"), "{text}");

    // That was the only copy: sold out on the website, with no Buy link.
    let print = reqwest::get(format!("{}/api/v1/content/acme/prints/old-archival", app.address)).await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(print["soldOut"], true);
    assert!(print.get("buyUrl").is_none());
    let painting = reqwest::get(format!("{}/api/v1/content/acme/products/old", app.address)).await.unwrap().json::<Value>().await.unwrap();
    assert_eq!(painting["prints"][0]["soldOut"], true);

    // Ticked off as shipped (and back).
    let id = list[0]["id"].as_str().unwrap();
    assert_eq!(artist.put(&format!("/sites/acme/orders/{id}"), json!({ "shipped": true })).await.0, StatusCode::NO_CONTENT);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    assert!(orders["orders"][0]["shippedAt"].is_string());
    assert_eq!(artist.put(&format!("/sites/acme/orders/{id}"), json!({ "shipped": false })).await.0, StatusCode::NO_CONTENT);
    // Its buyer and address can be corrected.
    let details = json!({ "details": {
        "customerName": "  Ana   Bell ", "customerEmail": "ana.bell@example.com", "customerPhone": "",
        "shippingAddress": { "name": "Ana Bell", "line1": "9 New Rd", "line2": "", "city": "Victoria", "state": "BC", "postal_code": "V8V 1A1", "country": "ca" }
    } });
    assert_eq!(artist.put(&format!("/sites/acme/orders/{id}"), details).await.0, StatusCode::NO_CONTENT);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    let order = &orders["orders"][0];
    assert_eq!(order["customerName"], "Ana Bell");
    assert_eq!(order["customerEmail"], "ana.bell@example.com");
    assert_eq!(order["customerPhone"], Value::Null);
    assert_eq!(order["shippingAddress"]["line1"], "9 New Rd");
    assert_eq!(order["shippingAddress"]["line2"], Value::Null);
    assert_eq!(order["shippingAddress"]["country"], "CA");
    assert_eq!(order["shippedAt"], Value::Null, "editing doesn't change shipped");
    let bad = json!({ "details": { "shippingAddress": { "country": "Canada" } } });
    assert_eq!(artist.put(&format!("/sites/acme/orders/{id}"), bad).await.0, StatusCode::BAD_REQUEST);
    // Another site's orders are off limits.
    assert_eq!(artist.get("/sites/other/orders").await.0, StatusCode::FORBIDDEN);

    // Unpaid checkouts (e.g. a bank transfer still pending) are acknowledged but not recorded.
    let mut pending = paid_checkout("cs_test_2", &link);
    pending["data"]["object"]["payment_status"] = json!("unpaid");
    assert_eq!(deliver(&app, "acme", &pending, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    assert_eq!(orders["orders"].as_array().unwrap().len(), 1);

    // Growing the edition puts it back on sale.
    let mut bigger = print_input_from(&created["print"]);
    bigger["editionSize"] = json!(5);
    let (status, updated) = artist.put("/sites/acme/prints/old-archival", json!({ "print": bigger })).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["print"]["soldOut"], false);
}

/// The dashboard's print input for an existing print document.
fn print_input_from(doc: &Value) -> Value {
    json!({
        "painting": doc["painting"], "title": doc["title"],
        "size": { "width": doc["size"]["width"], "height": doc["size"]["height"] },
        "editionSize": doc["editionSize"], "priceCents": doc["priceCents"], "forSale": doc["forSale"],
    })
}

#[actix_web::test]
async fn website_form_messages_land_in_the_dashboard_with_their_files() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    // "PNG!" base64-encoded.
    let form = json!({
        "formId": "commission",
        "formTitle": "Commission",
        "payload": { "fields": [
            { "fieldId": "name", "fieldName": "Name", "fieldType": "text", "value": "Ada" },
            { "fieldId": "email", "fieldName": "Email", "fieldType": "email", "value": "ada@example.com" },
            { "fieldId": "idea", "fieldName": "Idea", "fieldType": "textarea", "value": "My dog, in oils." },
            { "fieldId": "refs", "fieldName": "Photos", "fieldType": "file",
              "value": [{ "filename": "dog.png", "contentType": "image/png", "content": "UE5HIQ==" }] },
        ] },
        "metadata": { "userAgent": "test", "submittedAt": "2026-12-04T00:00:00Z", "submissionAttempt": 1, "referrer": "https://acme.test/commission" },
    });
    let sent = reqwest::Client::new()
        .post(format!("{}/api/v1/forms/acme/submissions", app.address))
        .json(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(sent.status(), StatusCode::CREATED);
    let missing = reqwest::Client::new()
        .post(format!("{}/api/v1/forms/nobody/submissions", app.address))
        .json(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let (status, body) = artist.get("/sites/acme/messages").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let message = &body["messages"][0];
    assert_eq!(message["formTitle"], "Commission");
    assert_eq!(message["name"], "Ada");
    assert_eq!(message["email"], "ada@example.com");
    assert_eq!(message["pageUrl"], "https://acme.test/commission");
    assert!(message["readAt"].is_null());
    assert_eq!(message["fields"][2], json!({ "name": "Idea", "value": "My dog, in oils." }));
    let file = &message["fields"][3]["attachments"][0];
    assert_eq!(file["filename"], "dog.png");
    let id = message["id"].as_str().unwrap();

    // The file, only for this site's signed-in users.
    let file_path = format!("/sites/acme/messages/{id}/files/{}", file["id"].as_str().unwrap());
    let response = artist.http.get(format!("{}/api/v1/dashboard{file_path}", app.address)).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "image/png");
    assert_eq!(response.bytes().await.unwrap().as_ref(), b"PNG!");
    let stranger = reqwest::Client::new().get(format!("{}/api/v1/dashboard{file_path}", app.address)).send().await.unwrap();
    assert_eq!(stranger.status(), StatusCode::UNAUTHORIZED);
    let (status, _) = artist.get("/sites/other/messages").await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = artist.put(&format!("/sites/acme/messages/{id}"), json!({ "read": true })).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(artist.get("/sites/acme/messages").await.1["messages"][0]["readAt"].is_string());
    let (status, _) = artist.delete(&format!("/sites/acme/messages/{id}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(artist.get("/sites/acme/messages").await.1["messages"], json!([]));
}

#[actix_web::test]
async fn print_drops_list_gallery_items_for_the_website_map() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let get = |path: String| async move { reqwest::get(path).await.unwrap() };

    let (status, _) = artist.put("/sites/acme/drops/2026", json!({ "drop": { "title": "2026", "artworks": ["nope"] } })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "only the site's own gallery items");
    let (status, body) =
        artist.put("/sites/acme/drops/2026", json!({ "drop": { "title": "2026", "description": "Plein air", "artworks": ["old"] } })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(artist.get("/sites/acme/drops").await.1["drops"][0]["artworks"], json!(["old"]));
    assert_eq!(artist.get("/sites/other/drops").await.0, StatusCode::FORBIDDEN);

    // The website: a Drops link from the site, and the drop with its pieces.
    let site: Value = get(format!("{}/api/v1/content/acme/site", app.address)).await.json().await.unwrap();
    assert_eq!(site["drops"], json!([{ "slug": "2026", "title": "2026" }]));
    let drop: Value = get(format!("{}/api/v1/content/acme/drops/2026", app.address)).await.json().await.unwrap();
    assert_eq!(drop["title"], "2026");
    assert_eq!(drop["artworks"][0]["slug"], "old");
    assert_eq!(drop["artworks"][0]["title"], "Old");
    let painting: Value = get(format!("{}/api/v1/content/acme/products/old", app.address)).await.json().await.unwrap();
    assert_eq!(painting["drop"], json!({ "slug": "2026", "title": "2026" }), "its page knows the drop it's in");
    let other: Value = get(format!("{}/api/v1/content/other/site", app.address)).await.json().await.unwrap();
    assert_eq!(other["drops"], json!([]));

    let (status, _) = artist.delete("/sites/acme/drops/2026").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(get(format!("{}/api/v1/content/acme/drops/2026", app.address)).await.status(), StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn photos_get_smaller_copies_made_once_and_kept() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    // A big scan, served from elsewhere (like the website's own /mount_pleasant.jpg).
    let scan = {
        let img = image::RgbImage::from_fn(2400, 3200, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::Cursor::new(&mut out), 90).encode_image(&img).unwrap();
        out
    };
    Mock::given(method("GET"))
        .and(path("/scan.jpg"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", "image/jpeg").set_body_bytes(scan))
        .expect(1)
        .mount(&app.stripe_server)
        .await;
    let src = format!("{}/scan.jpg", app.stripe_server.uri());
    sqlx::query("UPDATE documents SET data = jsonb_set(data, '{images}', $1) WHERE tenant_id = 'acme' AND doc_type = 'product' AND key = 'old'")
        .bind(json!([{ "url": src, "width": 2400, "height": 3200 }]))
        .execute(&app.db_pool)
        .await
        .unwrap();

    let sized = |tenant: &'static str, src: String, w: u32| {
        let encoded: String = src.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        let url = format!("{}/api/v1/media/{tenant}/sized?src={encoded}&w={w}", app.address);
        async move { reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap().get(url).send().await.unwrap() }
    };
    let first = sized("acme", src.clone(), 300).await;
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(first.headers()["content-type"], "image/jpeg");
    let small = image::load_from_memory(&first.bytes().await.unwrap()).unwrap();
    assert_eq!((small.width(), small.height()), (400, 533), "rounded up to 400 wide, same shape");
    // Kept: the second time doesn't fetch the scan again (the mock expects one fetch).
    assert_eq!(sized("acme", src.clone(), 400).await.status(), StatusCode::OK);
    let (kept,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM media_variants").fetch_one(&app.db_pool).await.unwrap();
    assert_eq!(kept, 1);

    // The home page's cover pictures get copies too (a cover picture that isn't on any artwork).
    let cover_src = format!("{}/cover.jpg", app.stripe_server.uri());
    Mock::given(method("GET"))
        .and(path("/cover.jpg"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", "image/jpeg").set_body_bytes({
            let img = image::RgbImage::from_fn(3000, 2000, |x, _| image::Rgb([(x % 256) as u8, 40, 90]));
            let mut out = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::Cursor::new(&mut out), 90).encode_image(&img).unwrap();
            out
        }))
        .mount(&app.stripe_server)
        .await;
    sqlx::query("UPDATE documents SET data = jsonb_set(data, '{cover}', $1) WHERE tenant_id = 'acme' AND doc_type = 'page' AND key = 'home'")
        .bind(json!({ "images": [{ "url": cover_src, "width": 3000, "height": 2000 }], "label": "Shop", "to": "/prints" }))
        .execute(&app.db_pool)
        .await
        .unwrap();
    let cover = sized("acme", cover_src.clone(), 1000).await;
    assert_eq!(cover.status(), StatusCode::OK, "cover pictures are the site's own photos too");
    let cover = image::load_from_memory(&cover.bytes().await.unwrap()).unwrap();
    assert_eq!(cover.width(), 1000);

    // Only the site's own photos.
    assert_eq!(sized("acme", "https://example.com/other.jpg".into(), 400).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(sized("other", src.clone(), 400).await.status(), StatusCode::NOT_FOUND);
}

#[actix_web::test]
async fn a_coming_soon_print_goes_on_sale_at_its_release_time() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let print = |release: &str| json!({ "painting": "old", "title": "Archival", "size": { "width": 24, "height": 36 },
        "editionSize": 15, "priceCents": 18000, "comingSoon": true, "releaseAt": release });
    let (status, body) = artist.post("/sites/acme/prints", json!({ "slug": "old-later", "print": print("2999-01-01T00:00:00Z") })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["print"]["releaseAt"], "2999-01-01T00:00:00Z");
    let (status, body) = artist.post("/sites/acme/prints", json!({ "slug": "old-now", "print": print("2026-12-08T09:00:00-08:00") })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["print"]["releaseAt"], "2026-12-08T17:00:00Z", "Pacific time stored as UTC");

    // Due: an hour past its release. Not due: far in the future.
    sqlx::query("UPDATE documents SET data = jsonb_set(data, '{releaseAt}', to_jsonb((now() - interval '1 hour')::text)) WHERE key = 'old-now'")
        .execute(&app.db_pool)
        .await
        .unwrap();
    let released = server::routes::dashboard::prints::release_due_prints(&app.db_pool, &app.stripe, &app.dashboard).await.unwrap();
    assert_eq!(released, 1);

    let get_print = |slug: &'static str| {
        let url = format!("{}/api/v1/content/acme/prints/{slug}", app.address);
        async move { reqwest::get(url).await.unwrap().json::<Value>().await.unwrap() }
    };
    let now_on_sale = get_print("old-now").await;
    assert_eq!(now_on_sale["comingSoon"], false);
    assert_eq!(now_on_sale["purchasable"], true, "its Stripe checkout was switched on");
    assert!(now_on_sale.get("releaseAt").is_none(), "the release time is used up");
    assert_eq!(get_print("old-later").await["comingSoon"], true);
    // Nothing more to do on the next check.
    assert_eq!(server::routes::dashboard::prints::release_due_prints(&app.db_pool, &app.stripe, &app.dashboard).await.unwrap(), 0);
}

#[actix_web::test]
async fn photo_copies_are_prepared_ahead_of_time() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let scan = {
        let img = image::RgbImage::from_fn(2400, 1800, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::Cursor::new(&mut out), 90).encode_image(&img).unwrap();
        out
    };
    Mock::given(method("GET"))
        .and(path("/wide.jpg"))
        .respond_with(ResponseTemplate::new(200).insert_header("content-type", "image/jpeg").set_body_bytes(scan))
        .expect(1)
        .mount(&app.stripe_server)
        .await;
    let src = format!("{}/wide.jpg", app.stripe_server.uri());
    sqlx::query("UPDATE documents SET data = jsonb_set(data, '{images}', $1) WHERE tenant_id = 'acme' AND doc_type = 'product' AND key = 'old'")
        .bind(json!([{ "url": src, "width": 2400, "height": 1800 }]))
        .execute(&app.db_pool)
        .await
        .unwrap();

    // One fetch of the original makes every size (2400 wide: 400, 1000 and 2000).
    assert_eq!(server::routes::media::prepare_copies(&app.db_pool).await.unwrap(), 3);
    let widths: Vec<(i32,)> = sqlx::query_as("SELECT width FROM media_variants ORDER BY width").fetch_all(&app.db_pool).await.unwrap();
    assert_eq!(widths, [(400,), (1000,), (2000,)]);
    // Nothing left to do next time (and no second fetch).
    assert_eq!(server::routes::media::prepare_copies(&app.db_pool).await.unwrap(), 0);
}

#[actix_web::test]
async fn the_home_page_cover_pictures_are_set_reworded_and_removed() {
    let app = spawn_app().await;
    seed_sites(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let home = || async { reqwest::get(format!("{}/api/v1/content/acme/pages/home", app.address)).await.unwrap().json::<Value>().await.unwrap() };

    let pictures = json!([
        { "url": "/cover.jpg", "width": 3000, "height": 2000, "alternativeText": "Mountains" },
        { "url": "/second.jpg", "width": 2000, "height": 3000 }
    ]);
    let (status, body) = artist.put("/sites/acme/home-cover", json!({ "images": pictures })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let page = home().await;
    assert_eq!(page["cover"]["images"][0]["url"], "/cover.jpg");
    assert_eq!(page["cover"]["images"][1]["url"], "/second.jpg", "in the order given");
    assert_eq!(page["cover"]["label"], "Shop my latest print drop");
    assert_eq!(page["cover"]["to"], "/prints");
    assert_eq!(page["blocks"][0]["title"], "Hello", "the rest of the page is untouched");

    // The button's words are reworded like any other text, and kept when the picture changes;
    // where it goes is not.
    let (_, doc) = artist.get("/sites/acme/documents/page/home").await;
    let mut data = doc["data"].clone();
    data["cover"]["label"] = json!("See the new prints");
    let version = doc["version"].as_i64().unwrap();
    let (status, saved) = artist.put("/sites/acme/documents/page/home", json!({ "data": data, "baseVersion": version })).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let mut moved = saved["data"].clone();
    moved["cover"]["to"] = json!("https://evil.example");
    let version = saved["version"].as_i64().unwrap();
    assert_eq!(artist.put("/sites/acme/documents/page/home", json!({ "data": moved, "baseVersion": version })).await.0, StatusCode::BAD_REQUEST);
    let other = json!({ "url": "/other.jpg", "width": 10, "height": 10 });
    assert_eq!(artist.put("/sites/acme/home-cover", json!({ "images": [other] })).await.0, StatusCode::OK);
    let page = home().await;
    assert_eq!(page["cover"]["images"].as_array().unwrap().len(), 1);
    assert_eq!(page["cover"]["images"][0]["url"], "/other.jpg");
    assert_eq!(page["cover"]["label"], "See the new prints");

    // Unsafe addresses are refused; another site's home page is off limits.
    let bad = json!({ "url": "javascript:alert(1)", "width": 10, "height": 10 });
    assert_eq!(artist.put("/sites/acme/home-cover", json!({ "images": [other, bad] })).await.0, StatusCode::BAD_REQUEST);
    let too_many = json!({ "images": vec![other.clone(); 21] });
    assert_eq!(artist.put("/sites/acme/home-cover", too_many).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(artist.put("/sites/other/home-cover", json!({ "images": [other] })).await.0, StatusCode::FORBIDDEN);

    // Removed: the home page is as before.
    assert_eq!(artist.put("/sites/acme/home-cover", json!({ "images": [] })).await.0, StatusCode::OK);
    assert!(home().await.get("cover").is_none());
}

#[actix_web::test]
async fn the_prints_page_opens_each_paintings_print_even_before_it_goes_on_sale() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let site = || async { reqwest::get(format!("{}/api/v1/content/acme/site", app.address)).await.unwrap().json::<Value>().await.unwrap() };
    let gallery = || async {
        let url = format!("{}/api/v1/content/acme/collections/gallery", app.address);
        reqwest::get(url).await.unwrap().json::<Value>().await.unwrap()["products"][0].clone()
    };
    assert_eq!(site().await["hasPrints"], false);
    assert!(gallery().await.get("printPageSlug").is_none());

    let soon = json!({ "painting": "old", "title": "Archival", "size": { "width": 8, "height": 10 }, "priceCents": 4000, "comingSoon": true });
    assert_eq!(artist.post("/sites/acme/prints", json!({ "slug": "old-small", "print": soon })).await.0, StatusCode::CREATED);
    assert_eq!(site().await["hasPrints"], true);
    let card = gallery().await;
    assert_eq!(card["printsAvailable"], false, "nothing to buy yet");
    assert_eq!(card["printPageSlug"], "old-small", "but the Prints page still shows it");
    assert_eq!(card["printFromCents"], 4000);
    assert_eq!(card["printCurrency"], "cad");

    // Once one is on sale, that's the one opened.
    let now = json!({ "painting": "old", "title": "Archival", "size": { "width": 24, "height": 36 }, "priceCents": 18000 });
    assert_eq!(artist.post("/sites/acme/prints", json!({ "slug": "old-big", "print": now })).await.0, StatusCode::CREATED);
    let card = gallery().await;
    assert_eq!(card["printsAvailable"], true);
    assert_eq!(card["printPageSlug"], "old-big");
    assert_eq!(card["printFromCents"], 4000, "the lowest price, even if that print isn't on sale yet");
}

#[actix_web::test]
async fn an_original_can_be_bought_online_once_and_is_then_sold() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let buy = || async {
        let response = reqwest::Client::new()
            .post(format!("{}/api/v1/checkout/acme/originals/old", app.address))
            .send()
            .await
            .unwrap();
        let status = response.status();
        (status, response.json::<Value>().await.unwrap_or(Value::Null))
    };
    let product = || async { reqwest::get(format!("{}/api/v1/content/acme/products/old", app.address)).await.unwrap().json::<Value>().await.unwrap() };

    // Inquiry only: not for sale online.
    let (status, _) = artist.put("/sites/acme/artworks/old/store", json!({ "originalAvailable": true })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(buy().await.0, StatusCode::CONFLICT);

    // With a price: a Stripe product, and the website can sell it.
    let bad = json!({ "originalAvailable": true, "originalPriceCents": 10 });
    assert_eq!(artist.put("/sites/acme/artworks/old/store", bad).await.0, StatusCode::BAD_REQUEST);
    let (status, body) = artist.put("/sites/acme/artworks/old/store", json!({ "originalAvailable": true, "originalPriceCents": 250000 })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let page = product().await;
    assert_eq!(page["store"]["originalAvailable"], true);
    assert_eq!(page["store"]["original"]["priceCents"], 250000);
    assert_eq!(page["store"]["original"]["active"], true);

    let (status, body) = buy().await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let session = stripe_calls(&app).await.into_iter().filter(|(p, _)| p == "/v1/checkout/sessions").last().unwrap().1;
    for expected in ["metadata%5Boriginal%5D=old", "line_items%5B0%5D%5Bquantity%5D=1", "cancel_url=https%3A%2F%2Facme.test%2Fproducts%2Fold"] {
        assert!(session.contains(expected), "{expected} missing from {session}");
    }
    assert!(!session.contains("metadata%5Bprint%5D"), "{session}");
    let hold = session.split("metadata%5Breservation%5D=").nth(1).unwrap().split('&').next().unwrap().to_string();

    // Held for that buyer: nobody else can start a checkout meanwhile.
    let (status, body) = buy().await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body["message"].as_str().unwrap().contains("buying this painting right now"), "{body}");

    // Paid: an order, the hold ends, and the painting is sold.
    let mut paid = paid_checkout("cs_original", "");
    paid["data"]["object"]["payment_link"] = Value::Null;
    paid["data"]["object"]["amount_total"] = json!(252000);
    paid["data"]["object"]["metadata"] = json!({ "tenant": "acme", "original": "old", "reservation": hold });
    assert_eq!(deliver(&app, "acme", &paid, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    assert_eq!(deliver(&app, "acme", &paid, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK, "a repeat is ignored");
    let (_, orders) = artist.get("/sites/acme/orders").await;
    let orders = orders["orders"].as_array().unwrap();
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0]["printName"], "Old (original painting)");
    assert_eq!(orders[0]["printSlug"], "original:old");
    let (held,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM print_reservations").fetch_one(&app.db_pool).await.unwrap();
    assert_eq!(held, 0);
    let page = product().await;
    assert_eq!(page["availability"]["status"], "sold");
    assert_eq!(page["store"]["originalAvailable"], false);
    let (status, body) = buy().await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body["message"].as_str().unwrap().contains("sold"), "{body}");
    let emails = app.email_server.received_requests().await.unwrap();
    let email: Value = serde_json::from_slice(&emails.last().unwrap().body).unwrap();
    assert!(email["text"].as_str().unwrap().contains("You sold an original: Old (original painting)"), "{email}");

    // Offering it again later (say, a returned sale) puts it back on sale and clears Sold.
    let (status, _) = artist.put("/sites/acme/artworks/old/store", json!({ "originalAvailable": true, "originalPriceCents": 260000 })).await;
    assert_eq!(status, StatusCode::OK);
    assert!(product().await.get("availability").is_none());
    assert_eq!(buy().await.0, StatusCode::OK);
}

#[actix_web::test]
async fn painting_and_print_views_are_counted_for_the_dashboard() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let print = json!({ "painting": "old", "title": "Archival", "size": { "width": 8, "height": 10 }, "priceCents": 4000 });
    assert_eq!(artist.post("/sites/acme/prints", json!({ "slug": "old-small", "print": print })).await.0, StatusCode::CREATED);

    let view = |body: &'static str, agent: &'static str| {
        let url = format!("{}/api/v1/views/acme", app.address);
        async move {
            reqwest::Client::new()
                .post(url)
                .header("content-type", "text/plain")
                .header("user-agent", agent)
                .body(body)
                .send()
                .await
                .unwrap()
                .status()
        }
    };
    const BROWSER: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari/605.1.15";
    for _ in 0..3 {
        assert_eq!(view(r#"{"kind":"print","slug":"old-small"}"#, BROWSER).await, StatusCode::NO_CONTENT);
    }
    assert_eq!(view(r#"{"kind":"artwork","slug":"old"}"#, BROWSER).await, StatusCode::NO_CONTENT);
    // Not counted: search engines, pages that don't exist.
    assert_eq!(view(r#"{"kind":"print","slug":"old-small"}"#, "Googlebot/2.1").await, StatusCode::NO_CONTENT);
    assert_eq!(view(r#"{"kind":"print","slug":"made-up"}"#, BROWSER).await, StatusCode::NO_CONTENT);
    // Refused: nonsense.
    assert_eq!(view(r#"{"kind":"page","slug":"old"}"#, BROWSER).await, StatusCode::BAD_REQUEST);
    assert_eq!(view("not json", BROWSER).await, StatusCode::BAD_REQUEST);

    let (status, views) = artist.get("/sites/acme/views").await;
    assert_eq!(status, StatusCode::OK, "{views}");
    assert_eq!(views["prints"]["old-small"], json!({ "last7": 3, "last30": 3, "total": 3 }));
    assert_eq!(views["artworks"]["old"]["total"], 1);
    assert!(views["prints"].get("made-up").is_none());
    // Only what the page saw: no addresses or anything else stored.
    let (columns,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM information_schema.columns WHERE table_name = 'page_views'")
        .fetch_one(&app.db_pool)
        .await
        .unwrap();
    assert_eq!(columns, 5);
    // Another site's numbers are private.
    assert_eq!(artist.get("/sites/other/views").await.0, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn the_buyer_can_be_emailed_about_their_order() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;
    let mut paid = paid_checkout("cs_talk", "");
    paid["data"]["object"]["payment_link"] = Value::Null;
    assert_eq!(deliver(&app, "acme", &paid, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    let id = orders["orders"][0]["id"].as_str().unwrap().to_string();
    let reference = id.replace('-', "")[..8].to_uppercase();
    let sent_before = app.email_server.received_requests().await.unwrap().len();

    Mock::given(method("POST"))
        .and(path("/emails/batch"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "id": "e1" }] })))
        .mount(&app.email_server)
        .await;
    let path = format!("/sites/acme/orders/{id}/messages");
    let message = json!({ "subject": "Your print has shipped", "body": "Hi Ana,\n\nYour print is on its way: **tracking 123**." });
    let (status, body) = artist.post(&path, message).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["message"]["sentTo"], "ana@example.com");

    // One email to the buyer, in the site's design, about this order, with no unsubscribe link,
    // and replies going to the artist.
    let emails = app.email_server.received_requests().await.unwrap();
    assert_eq!(emails.len(), sent_before + 1);
    let sent: Value = serde_json::from_slice(&emails.last().unwrap().body).unwrap();
    let email = if sent.is_array() { sent[0].clone() } else { sent };
    assert_eq!(email["to"].to_string().contains("ana@example.com"), true, "{email}");
    assert_eq!(email["subject"], "Your print has shipped");
    assert!(email["reply_to"].to_string().contains("artist@acme.test"), "{email}");
    let html = email["html"].as_str().unwrap();
    assert!(html.contains("<strong>tracking 123</strong>"), "{html}");
    assert!(html.contains(&format!("your order #{reference}")), "{html}");
    assert!(!html.contains("Unsubscribe") && !html.contains("mailing list"), "{html}");

    // It's kept on the order.
    let (_, history) = artist.get(&path).await;
    assert_eq!(history["messages"].as_array().unwrap().len(), 1);
    assert_eq!(history["messages"][0]["subject"], "Your print has shipped");

    // Nothing to send, no subject, or no address: refused.
    assert_eq!(artist.post(&path, json!({ "subject": "Hi", "body": "  " })).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(artist.post(&path, json!({ "subject": "", "body": "Hi" })).await.0, StatusCode::BAD_REQUEST);
    let no_email = json!({ "details": { "customerName": "Ana", "shippingAddress": { "line1": "1 Main St", "country": "CA" } } });
    assert_eq!(artist.put(&format!("/sites/acme/orders/{id}"), no_email).await.0, StatusCode::NO_CONTENT);
    let (status, body) = artist.post(&path, json!({ "subject": "Hi", "body": "Hi" })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["message"].as_str().unwrap().contains("no email address"), "{body}");
    // Another site's orders are off limits.
    assert_eq!(artist.post(&format!("/sites/other/orders/{id}/messages"), json!({ "subject": "Hi", "body": "Hi" })).await.0, StatusCode::FORBIDDEN);
}

#[actix_web::test]
async fn supplies_are_sold_by_the_unit_with_tax_for_pickup() {
    let app = spawn_app().await;
    seed_shop(&app).await;
    mount_fake_stripe(&app).await;
    let boss = superadmin(&app).await;
    let artist = editor(&app, &boss).await;

    let spindle = json!({ "supply": {
        "name": "Railing spindle", "unit": "spindle", "priceCents": 1199, "maxQuantity": 500,
        "specs": [{ "label": "Height", "value": "36 in" }], "pickupAddress": "7047 149 St, Surrey, BC"
    } });
    let (status, body) = artist.put("/sites/acme/supplies/spindle", spindle.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // One Stripe product, its price marked "tax added on top".
    let product = stripe_calls(&app).await.into_iter().find(|(p, _)| p == "/v1/products").unwrap().1;
    assert!(product.contains("default_price_data%5Btax_behavior%5D=exclusive") && product.contains("unit_amount%5D=1199"), "{product}");
    // A new price changes the Stripe price; the same save again changes nothing.
    let mut cheaper = spindle.clone();
    cheaper["supply"]["priceCents"] = json!(1099);
    assert_eq!(artist.put("/sites/acme/supplies/spindle", cheaper.clone()).await.0, StatusCode::OK);
    let prices = stripe_calls(&app).await.into_iter().filter(|(p, _)| p == "/v1/prices").count();
    assert_eq!(prices, 1);
    assert_eq!(artist.put("/sites/acme/supplies/spindle", cheaper).await.0, StatusCode::OK);
    assert_eq!(stripe_calls(&app).await.into_iter().filter(|(p, _)| p == "/v1/prices").count(), 1);

    // The website sees it without Stripe ids.
    let page: Value = reqwest::get(format!("{}/api/v1/content/acme/supplies/spindle", app.address)).await.unwrap().json().await.unwrap();
    assert_eq!(page["priceCents"], 1099);
    assert_eq!(page["pickupAddress"], "7047 149 St, Surrey, BC");
    assert!(page.get("stripe").is_none());

    // Checkout: that many, tax by Stripe, phone and billing address, no shipping.
    let buy = |quantity: u32| {
        let url = format!("{}/api/v1/checkout/acme/supplies/spindle", app.address);
        async move { reqwest::Client::new().post(url).json(&json!({ "quantity": quantity })).send().await.unwrap().status() }
    };
    assert_eq!(buy(0).await, StatusCode::BAD_REQUEST);
    assert_eq!(buy(501).await, StatusCode::BAD_REQUEST);
    assert_eq!(buy(120).await, StatusCode::OK);
    let session = stripe_calls(&app).await.into_iter().filter(|(p, _)| p == "/v1/checkout/sessions").last().unwrap().1;
    for expected in [
        "line_items%5B0%5D%5Bquantity%5D=120",
        "automatic_tax%5Benabled%5D=true",
        "phone_number_collection%5Benabled%5D=true",
        "billing_address_collection=required",
        "metadata%5Bsupply%5D=spindle",
        "metadata%5Btenant%5D=acme",
        "cancel_url=https%3A%2F%2Facme.test%2Fshop%2Fspindle",
    ] {
        assert!(session.contains(expected), "{expected} missing from {session}");
    }
    assert!(!session.contains("shipping_address_collection") && !session.contains("shipping_options"), "{session}");

    // Paid: an order for pickup.
    let mut paid = paid_checkout("cs_spindles", "");
    paid["data"]["object"]["payment_link"] = Value::Null;
    paid["data"]["object"]["metadata"] = json!({ "tenant": "acme", "supply": "spindle", "quantity": "120" });
    assert_eq!(deliver(&app, "acme", &paid, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    let order = &orders["orders"][0];
    assert_eq!(order["printName"], "Railing spindle");
    assert_eq!(order["quantity"], 120);
    assert_eq!(order["printSlug"], "supply:spindle");
    assert_eq!(order["shippingMethod"], "Pickup at 7047 149 St, Surrey, BC");

    // Sites sharing a Stripe account: another site's sale is ignored here.
    let mut theirs = paid_checkout("cs_theirs", "");
    theirs["data"]["object"]["payment_link"] = Value::Null;
    theirs["data"]["object"]["metadata"] = json!({ "tenant": "someone-else", "supply": "spindle", "quantity": "3" });
    assert_eq!(deliver(&app, "acme", &theirs, common::STRIPE_WEBHOOK_SECRET).await, StatusCode::OK);
    let (_, orders) = artist.get("/sites/acme/orders").await;
    assert_eq!(orders["orders"].as_array().unwrap().len(), 1);

    // Switched off: not listed and can't be bought.
    let mut off = spindle.clone();
    off["supply"]["active"] = json!(false);
    assert_eq!(artist.put("/sites/acme/supplies/spindle", off).await.0, StatusCode::OK);
    let list: Value = reqwest::get(format!("{}/api/v1/content/acme/supplies", app.address)).await.unwrap().json().await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 0);
    assert_eq!(buy(1).await, StatusCode::CONFLICT);
    // Bad input, or another site: refused.
    let mut bad = spindle.clone();
    bad["supply"]["pickupAddress"] = json!("");
    assert_eq!(artist.put("/sites/acme/supplies/spindle", bad).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(artist.put("/sites/other/supplies/spindle", spindle).await.0, StatusCode::FORBIDDEN);
}
