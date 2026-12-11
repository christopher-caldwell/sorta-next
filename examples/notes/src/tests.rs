//! The site through its real router, in-process: no port, no server.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use std::fs;

use sorta_next::testing::{get, post_form, pretty, send};

#[tokio::test]
async fn index_snapshot() {
    let page = get(&crate::router(), "/").await;
    assert_eq!(page.status, StatusCode::OK);
    // The stylesheet's URL has a hash of the CSS; keep it out of the snapshot.
    let body = page.text().replace(crate::styles::HREF, "/styles.HASH.css");
    insta::assert_snapshot!("index", pretty(&body));
}

#[tokio::test]
async fn unknown_note_and_unknown_url_share_the_404_page() {
    let router = crate::router();
    let missing = get(&router, "/notes/999").await;
    let unknown = get(&router, "/nope").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert!(missing.text().contains("<html"), "inside the root layout");
    assert_eq!(missing.text(), unknown.text());
}

#[tokio::test]
async fn invalid_post_shows_the_form_again_with_the_error_and_the_typed_values() {
    let page = post_form(&crate::router(), "/new", &[("title", ""), ("body", "typed & body"), ("tag", "mytag")]).await;
    assert_eq!(page.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(page.text().contains("<html"), "inside the root layout: {}", page.text());
    assert!(page.text().contains("Title is required"));
    assert!(page.text().contains("typed &amp; body"));
    assert!(page.text().contains(r#"value="mytag""#));
}

#[tokio::test]
async fn valid_post_redirects_to_the_new_note() {
    let router = crate::router();
    let answer = post_form(&router, "/new", &[("title", "Hi"), ("body", "There"), ("tag", "")]).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.headers[header::LOCATION], "/notes/3");
    let page = get(&router, "/notes/3").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text().contains("Hi"));
}

#[tokio::test]
async fn admin_needs_the_cookie() {
    let router = crate::router();
    let refused = get(&router, "/admin").await;
    assert_eq!(refused.status, StatusCode::SEE_OTHER);
    assert_eq!(refused.headers[header::LOCATION], "/login");

    let request = Request::get("/admin").header(header::COOKIE, "admin=1").body(Body::empty()).unwrap();
    let page = send(&router, request).await;
    assert_eq!(page.status, StatusCode::OK);
    // The admin layout's own addition to <head>.
    assert!(page.text().contains(r#"<meta name="robots" content="noindex">"#), "{}", page.text());
}

#[tokio::test]
async fn admin_middleware_covers_the_folder_and_its_no_store_turns_off_the_validator() {
    let router = crate::router();
    // The redirect is inside the folder too.
    let refused = get(&router, "/admin").await;
    assert_eq!(refused.headers[header::CACHE_CONTROL], "private, no-store");

    let request = Request::get("/admin").header(header::COOKIE, "admin=1").body(Body::empty()).unwrap();
    let page = send(&router, request).await;
    assert_eq!(page.headers[header::CACHE_CONTROL], "private, no-store");
    assert_eq!(page.headers["x-robots-tag"], "noindex");
    assert!(!page.headers.contains_key(header::ETAG), "no-store: nothing to revalidate");

    // A layer built from the state counts every request in the folder, the redirect included.
    assert_eq!(refused.headers["x-admin-request"], "1");
    assert_eq!(page.headers["x-admin-request"], "2");

    // Outside the folder: no such headers, and the validator as usual.
    let home = get(&router, "/").await;
    assert!(!home.headers.contains_key("x-robots-tag") && !home.headers.contains_key("x-admin-request"));
    assert!(home.headers.contains_key(header::ETAG));
}

#[tokio::test]
async fn api_notes_is_json() {
    let answer = get(&crate::router(), "/api/notes").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.headers[header::CONTENT_TYPE], "application/json");
    assert!(answer.text().starts_with(r#"[{"id":1,"#));
}

// --- Static pages: /login and the GET of /new are `.prerender()`; everything else is dynamic.

/// The site served from a fresh export, as `SORTA_NEXT_EXPORT_DIR` would make `router()` do.
async fn exported_site() -> (tempfile::TempDir, axum::Router) {
    let dir = tempfile::tempdir().unwrap();
    let report = sorta_next::export::export(crate::site(), crate::app::FIXED_PATHS, dir.path()).await.unwrap();
    let written: Vec<&str> = report.written.iter().map(|page| page.path.as_str()).collect();
    assert_eq!(written, ["/login", "/new"], "{report}");
    let router = sorta_next::exported::serve(crate::site(), dir.path());
    (dir, router)
}

#[tokio::test]
async fn only_the_prerendered_pages_are_exported() {
    assert_eq!(crate::app::FIXED_PATHS, ["/", "/admin", "/login", "/new"]);
    let dir = tempfile::tempdir().unwrap();
    let report = sorta_next::export::export(crate::site(), crate::app::FIXED_PATHS, dir.path()).await.unwrap();
    let skipped: Vec<(&str, StatusCode)> =
        report.skipped.iter().map(|page| (page.path.as_str(), page.status)).collect();
    // `/` reads the notes; `/admin` reads a cookie (and redirects without it).
    assert_eq!(skipped, [("/", StatusCode::OK), ("/admin", StatusCode::SEE_OTHER)]);
    assert!(!dir.path().join("index.html").exists(), "/ is never exported");
    assert!(dir.path().join("new/index.html.br").is_file());
}

#[tokio::test]
async fn exported_new_is_served_from_the_file_and_post_still_reaches_the_handler() {
    let (dir, router) = exported_site().await;
    fs::write(dir.path().join("new/index.html"), "from the file").unwrap();
    assert_eq!(get(&router, "/new").await.text(), "from the file");

    let invalid = post_form(&router, "/new", &[("title", ""), ("body", "b"), ("tag", "")]).await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(invalid.text().contains("Title is required"));
    let valid = post_form(&router, "/new", &[("title", "Hi"), ("body", "There"), ("tag", "")]).await;
    assert_eq!(valid.status, StatusCode::SEE_OTHER);
    // `/` is still rendered per request, so it shows the new note.
    assert!(get(&router, "/").await.text().contains("Hi"));
}

#[tokio::test]
async fn exported_page_is_brotli_from_the_file_and_dynamic_pages_are_compressed_on_the_fly() {
    let (dir, router) = exported_site().await;
    let accept =
        |path: &str| Request::get(path).header(header::ACCEPT_ENCODING, "br, gzip").body(Body::empty()).unwrap();
    let login = send(&router, accept("/login")).await;
    assert_eq!(login.headers[header::CONTENT_ENCODING], "br");
    assert!(login.headers[header::ETAG].to_str().unwrap().starts_with('"'), "a strong tag: answered from the file");
    assert_eq!(
        login.headers[header::CONTENT_LENGTH],
        fs::metadata(dir.path().join("login/index.html.br")).unwrap().len().to_string()
    );

    let index = send(&router, accept("/")).await;
    assert_eq!(index.headers[header::CONTENT_ENCODING], "br");
    assert!(index.headers[header::ETAG].to_str().unwrap().starts_with("W/"), "a weak tag: rendered");
}

#[tokio::test]
async fn without_an_export_directory_every_page_renders() {
    let router = crate::router();
    for path in ["/", "/login", "/new", "/notes/1"] {
        let page = get(&router, path).await;
        assert_eq!(page.status, StatusCode::OK, "{path}");
        assert!(page.text().contains("<html"), "{path}");
        assert!(page.headers[header::ETAG].to_str().unwrap().starts_with("W/"), "rendered: {path}");
    }
}

#[tokio::test]
async fn the_form_component_loads_its_script_which_is_served_precompressed() {
    let router = crate::router();
    let form = get(&router, "/new").await;
    assert!(form.text().contains(&format!(r#"<script type="module" src="{}"></script>"#, crate::scripts::NOTE_FORM)));
    let request =
        Request::get(crate::scripts::NOTE_FORM).header(header::ACCEPT_ENCODING, "gzip").body(Body::empty()).unwrap();
    let script = send(&router, request).await;
    assert_eq!(script.status, StatusCode::OK);
    assert_eq!(script.headers[header::CONTENT_TYPE], "text/javascript; charset=utf-8");
    assert_eq!(script.headers[header::CONTENT_ENCODING], "gzip");
    assert_eq!(script.headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
}
