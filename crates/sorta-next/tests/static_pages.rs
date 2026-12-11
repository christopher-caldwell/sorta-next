//! `.prerender()`, `sorta_next::export`, `sorta_next::exported` and `sorta_next::compression()` against a
//! small hand-built site.

use std::{fs, io::Read as _};

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
    response::Redirect,
    routing::get,
};
use sorta_next::{Meta, Page, Prerender, export, exported, testing};
use tower::ServiceExt as _;

fn layout(meta: &Meta, children: &str) -> String {
    format!("<!DOCTYPE html><html><title>{}</title><body>{children}</body></html>", meta.title)
}

/// Long enough to be worth compressing.
fn text(name: &str) -> String {
    format!("<p>{name}: {}</p>", "All work and no play makes a dull page. ".repeat(40))
}

async fn about() -> Page {
    Page::new("About", text("about")).prerender()
}

async fn contact() -> Page {
    Page::new("Contact", text("contact form")).prerender()
}

async fn contact_post() -> &'static str {
    "posted"
}

async fn docs_intro() -> Page {
    Page::new("Intro", text("intro")).prerender()
}

async fn dynamic() -> Page {
    Page::new("Dynamic", text("dynamic"))
}

async fn gone() -> Page {
    Page::new("Gone", "gone").status(StatusCode::NOT_FOUND).prerender()
}

async fn moved() -> Redirect {
    Redirect::permanent("/about")
}

fn site() -> Router {
    let router = Router::new()
        .route("/", get(about))
        .route("/about", get(about))
        .route("/contact", get(contact).post(contact_post))
        .route("/docs/intro", get(docs_intro))
        .route("/dynamic", get(dynamic))
        .route("/gone", get(gone))
        .route("/moved", get(moved));
    sorta_next::with_layout(router, layout)
}

const PATHS: &[&str] = &["/", "/about", "/contact", "/docs/intro", "/dynamic", "/moved"];

/// Sends `request` and returns the raw body bytes (compressed bodies are not UTF-8).
async fn raw(router: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, Bytes) {
    let response = router.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap())
}

fn request(method: Method, path: &str, headers: &[(&str, &str)]) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(path);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    builder.body(Body::empty()).unwrap()
}

fn unbrotli(bytes: &[u8]) -> String {
    let mut out = String::new();
    brotli::Decompressor::new(bytes, 4096).read_to_string(&mut out).unwrap();
    out
}

fn ungzip(bytes: &[u8]) -> String {
    let mut out = String::new();
    flate2::read::GzDecoder::new(bytes).read_to_string(&mut out).unwrap();
    out
}

/// An export of [`site`] in a fresh temporary directory.
async fn exported_site() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    export::export(site(), PATHS, dir.path()).await.unwrap();
    dir
}

// --- .prerender() ---

#[tokio::test]
async fn prerender_marker_survives_layouts_and_changes_nothing_else() {
    async fn plain() -> Page {
        Page::new("About", text("about"))
    }
    let marked = sorta_next::with_layout(Router::new().route("/", get(about)), layout);
    let unmarked = sorta_next::with_layout(Router::new().route("/", get(plain)), layout);
    let response = marked.clone().oneshot(request(Method::GET, "/", &[])).await.unwrap();
    assert_eq!(response.extensions().get::<Prerender>(), Some(&Prerender));
    let unmarked_response = unmarked.clone().oneshot(request(Method::GET, "/", &[])).await.unwrap();
    assert_eq!(unmarked_response.extensions().get::<Prerender>(), None);

    let (a, b) = (testing::get(&marked, "/").await, testing::get(&unmarked, "/").await);
    assert_eq!((a.status, a.headers, a.body), (b.status, b.headers, b.body));
}

// --- export ---

#[tokio::test]
async fn export_writes_html_brotli_and_gzip_of_the_rendered_page() {
    let dir = exported_site().await;
    for (path, file_dir) in [("/", dir.path().to_path_buf()), ("/docs/intro", dir.path().join("docs/intro"))] {
        let rendered = testing::get(&site(), path).await.text();
        assert!(rendered.starts_with("<!DOCTYPE html>"), "inside the layout");
        assert_eq!(fs::read_to_string(file_dir.join("index.html")).unwrap(), rendered, "{path}");
        assert_eq!(unbrotli(&fs::read(file_dir.join("index.html.br")).unwrap()), rendered, "{path}");
        assert_eq!(ungzip(&fs::read(file_dir.join("index.html.gz")).unwrap()), rendered, "{path}");
        // gzip records its level in the header: 2 means "maximum compression".
        assert_eq!(fs::read(file_dir.join("index.html.gz")).unwrap()[8], 2);
    }
    assert!(dir.path().join(exported::MARKER_FILE).is_file());
}

#[tokio::test]
async fn export_skips_unmarked_responses_and_reports_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let report = export::export(site(), PATHS, dir.path()).await.unwrap();
    let written: Vec<&str> = report.written.iter().map(|page| page.path.as_str()).collect();
    assert_eq!(written, ["/", "/about", "/contact", "/docs/intro"]);
    let skipped: Vec<(&str, StatusCode)> =
        report.skipped.iter().map(|page| (page.path.as_str(), page.status)).collect();
    assert_eq!(skipped, [("/dynamic", StatusCode::OK), ("/moved", StatusCode::PERMANENT_REDIRECT)]);
    assert!(!dir.path().join("dynamic").exists());
    assert!(!dir.path().join("moved").exists());

    let about = &report.written[1];
    assert_eq!(about.html as u64, fs::metadata(dir.path().join("about/index.html")).unwrap().len());
    assert_eq!(about.br as u64, fs::metadata(dir.path().join("about/index.html.br")).unwrap().len());
    assert_eq!(about.gz as u64, fs::metadata(dir.path().join("about/index.html.gz")).unwrap().len());
    assert!(about.br < about.gz && about.gz < about.html);

    let printed = report.to_string();
    assert_eq!(printed.lines().count(), PATHS.len(), "{printed}");
    assert!(
        printed
            .contains(&format!("/about       exported  html {} B, br {} B, gz {} B", about.html, about.br, about.gz)),
        "{printed}"
    );
    assert!(
        printed.contains("/moved       skipped   not .prerender(), rendered per request (308 Permanent Redirect"),
        "{printed}"
    );
}

#[tokio::test]
async fn marked_page_that_is_not_200_fails_and_leaves_the_previous_export() {
    let dir = exported_site().await;
    let error = export::export(site(), &["/about", "/gone"], dir.path()).await.unwrap_err();
    assert!(
        matches!(&error, export::Error::Status { path, status } if path == "/gone" && *status == StatusCode::NOT_FOUND)
    );
    assert!(error.to_string().starts_with("/gone is marked .prerender() but answered 404 Not Found."), "{error}");
    assert!(dir.path().join("docs/intro/index.html").is_file(), "nothing deleted");
}

#[tokio::test]
async fn stale_pages_are_removed() {
    let dir = exported_site().await;
    fs::write(dir.path().join("leftover.txt"), "x").unwrap();
    let report = export::export(site(), &["/about"], dir.path()).await.unwrap();
    assert_eq!(report.written.len(), 1);
    let mut left: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, [exported::MARKER_FILE, "about"]);
}

#[tokio::test]
async fn directory_not_written_by_an_export_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("precious.txt"), "keep me").unwrap();
    let error = export::export(site(), PATHS, dir.path()).await.unwrap_err();
    assert!(matches!(&error, export::Error::UnsafeDir(refused) if refused == dir.path()));
    assert!(error.to_string().contains("has no .sorta-next-export file"), "{error}");
    assert_eq!(fs::read_to_string(dir.path().join("precious.txt")).unwrap(), "keep me");
    assert!(!dir.path().join("about").exists());

    // An empty directory, or one that does not exist yet, is fine.
    let empty = tempfile::tempdir().unwrap();
    export::export(site(), PATHS, empty.path()).await.unwrap();
    export::export(site(), PATHS, &empty.path().join("new/nested")).await.unwrap();
    assert!(empty.path().join("new/nested/about/index.html").is_file());
}

#[tokio::test]
async fn unsafe_paths_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for path in ["/../escape", "/a/", "about", "//x"] {
        let error = export::export(site(), &[path], dir.path()).await.unwrap_err();
        assert!(matches!(&error, export::Error::BadPath(bad) if bad == path), "{path}: {error}");
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn export_renders_fresh_pages_even_through_a_served_export() {
    let dir = exported_site().await;
    fs::write(dir.path().join("about/index.html"), "stale").unwrap();
    let served = exported::serve(site(), dir.path());
    assert_eq!(testing::get(&served, "/about").await.body, "stale");
    export::export(served, &["/about"], dir.path()).await.unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("about/index.html")).unwrap(),
        testing::get(&site(), "/about").await.body
    );
}

// --- serving ---

#[tokio::test]
async fn serving_picks_brotli_then_gzip_then_identity() {
    let dir = exported_site().await;
    let router = exported::serve(site(), dir.path());
    let html = fs::read(dir.path().join("about/index.html")).unwrap();
    let br = fs::read(dir.path().join("about/index.html.br")).unwrap();
    let gz = fs::read(dir.path().join("about/index.html.gz")).unwrap();
    for (accept, encoding, expected) in [
        (Some("gzip, deflate, br"), Some("br"), &br),
        (Some("br;q=0.1, gzip;q=1"), Some("br"), &br),
        (Some("gzip"), Some("gzip"), &gz),
        (Some("br;q=0, gzip"), Some("gzip"), &gz),
        (Some("*"), Some("br"), &br),
        (Some("*;q=0, gzip"), Some("gzip"), &gz),
        (Some("deflate"), None, &html),
        (Some("br;q=0, gzip;q=0"), None, &html),
        (Some("identity;q=0"), None, &html),
        (None, None, &html),
    ] {
        let headers: Vec<(&str, &str)> = accept.map(|value| ("accept-encoding", value)).into_iter().collect();
        let (status, headers, body) = raw(&router, request(Method::GET, "/about", &headers)).await;
        assert_eq!(status, StatusCode::OK, "{accept:?}");
        assert_eq!(headers.get(header::CONTENT_ENCODING).map(|v| v.to_str().unwrap()), encoding, "{accept:?}");
        assert_eq!(&body[..], &expected[..], "{accept:?}");
    }
}

#[tokio::test]
async fn served_file_has_every_header_and_etags_differ_per_encoding() {
    let dir = exported_site().await;
    let router = exported::serve(site(), dir.path());
    let mut etags = Vec::new();
    for accept in ["br", "gzip", "identity"] {
        let (_, headers, body) = raw(&router, request(Method::GET, "/about", &[("accept-encoding", accept)])).await;
        assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(headers[header::CONTENT_LENGTH], body.len().to_string());
        assert_eq!(headers[header::VARY], "accept-encoding");
        let etag = headers[header::ETAG].to_str().unwrap().to_owned();
        assert!(etag.starts_with('"') && etag.ends_with('"'), "strong: {etag}");
        etags.push(etag);
        let modified = headers[header::LAST_MODIFIED].to_str().unwrap();
        let file_time = fs::metadata(dir.path().join("about/index.html")).unwrap().modified().unwrap();
        let header_time = httpdate::parse_http_date(modified).unwrap();
        assert!(file_time.duration_since(header_time).unwrap().as_secs() < 2, "{modified}");
    }
    etags.dedup();
    assert_eq!(etags.len(), 3, "{etags:?}");
}

#[tokio::test]
async fn matching_if_none_match_is_304() {
    let dir = exported_site().await;
    let router = exported::serve(site(), dir.path());
    let (_, headers, _) = raw(&router, request(Method::GET, "/about", &[("accept-encoding", "br")])).await;
    let etag = headers[header::ETAG].to_str().unwrap().to_owned();

    let (status, headers, body) =
        raw(&router, request(Method::GET, "/about", &[("accept-encoding", "br"), ("if-none-match", &etag)])).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_eq!(headers[header::ETAG], etag.as_str());
    assert_eq!(headers[header::VARY], "accept-encoding");

    // The brotli tag does not match the gzip file.
    let (status, ..) =
        raw(&router, request(Method::GET, "/about", &[("accept-encoding", "gzip"), ("if-none-match", &etag)])).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn head_has_the_headers_and_no_body() {
    let dir = exported_site().await;
    let router = exported::serve(site(), dir.path());
    let (status, headers, body) = raw(&router, request(Method::HEAD, "/about", &[("accept-encoding", "br")])).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    assert_eq!(headers[header::CONTENT_ENCODING], "br");
    let br_len = fs::metadata(dir.path().join("about/index.html.br")).unwrap().len();
    assert_eq!(headers[header::CONTENT_LENGTH], br_len.to_string());
}

#[tokio::test]
async fn query_strings_are_ignored_for_lookup() {
    let dir = exported_site().await;
    fs::write(dir.path().join("about/index.html"), "from the file").unwrap();
    let router = exported::serve(site(), dir.path());
    assert_eq!(testing::get(&router, "/about?utm_source=x").await.body, "from the file");
}

#[tokio::test]
async fn other_methods_and_unexported_paths_reach_the_router() {
    let dir = exported_site().await;
    fs::write(dir.path().join("contact/index.html"), "from the file").unwrap();
    let router = exported::serve(site(), dir.path());
    assert_eq!(testing::get(&router, "/contact").await.body, "from the file");
    let posted = testing::send(&router, request(Method::POST, "/contact", &[])).await;
    assert_eq!((posted.status, posted.text().as_str()), (StatusCode::OK, "posted"));
    let put = testing::send(&router, request(Method::PUT, "/contact", &[])).await;
    assert_eq!(put.status, StatusCode::METHOD_NOT_ALLOWED);

    let dynamic = testing::get(&router, "/dynamic").await;
    assert_eq!(dynamic.body, testing::get(&site(), "/dynamic").await.text());
    assert_eq!(testing::get(&router, "/nope").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn path_traversal_is_never_served() {
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("index.html"), "secret").unwrap();
    let dir = exported_site().await;
    fs::write(dir.path().join("docs/index.html"), "docs index").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();
    let router = exported::serve(site(), dir.path());

    assert_eq!(testing::get(&router, "/docs").await.body, "docs index", "a real exported directory");
    for path in ["/docs/intro/..", "/docs/../docs", "/./docs", "/docs/", "/docs//intro", "/linked", "/%2e%2e/etc"] {
        let page = testing::get(&router, path).await;
        assert_ne!(page.body, "secret", "{path}");
        assert_ne!(page.body, "docs index", "{path}");
        assert_eq!(page.status, StatusCode::NOT_FOUND, "{path}: the router's answer");
    }
}

#[test]
#[should_panic(expected = "does not exist. Run `<site> export")]
fn a_configured_export_directory_that_is_missing_panics() {
    let dir = tempfile::tempdir().unwrap();
    let _ = exported::serve(site(), dir.path().join("not-exported-yet"));
}

#[test]
fn the_missing_directory_message_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("not-exported-yet");
    let panic = std::panic::catch_unwind(|| exported::serve(site(), &missing)).unwrap_err();
    let message = panic.downcast_ref::<String>().unwrap();
    assert!(message.contains(&format!("the export directory {} does not exist", missing.display())), "{message}");
}

#[test]
#[should_panic(expected = "is not an export directory: it has no .sorta-next-export file")]
fn serving_a_directory_no_export_wrote_panics() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("index.html"), "whatever").unwrap();
    let _ = exported::serve(site(), dir.path());
}

#[tokio::test]
async fn index_can_be_extended_at_runtime() {
    let dir = exported_site().await;
    let index = exported::Index::scan(dir.path()).unwrap();
    assert_eq!(index.paths(), ["/", "/about", "/contact", "/docs/intro"]);
    let router = exported::serve_index(site(), index.clone());
    assert!(testing::get(&router, "/dynamic").await.headers.get(header::ETAG).is_none());

    // What an on-demand cache would do: write the files in the export layout, then insert.
    let page_dir = exported::page_dir(dir.path(), "/dynamic").unwrap();
    fs::create_dir_all(&page_dir).unwrap();
    fs::write(page_dir.join("index.html"), "cached").unwrap();
    assert!(index.insert("/dynamic", exported::Entry::from_dir(&page_dir).unwrap().unwrap()));
    assert!(!index.insert("/../x", exported::Entry::from_dir(&page_dir).unwrap().unwrap()));
    assert_eq!(testing::get(&router, "/dynamic").await.body, "cached");
}

// --- compression ---

#[tokio::test]
async fn exported_responses_are_not_compressed_again() {
    let dir = exported_site().await;
    let br = fs::read(dir.path().join("about/index.html.br")).unwrap();
    let html = fs::read(dir.path().join("about/index.html")).unwrap();
    // Either order of the two layers.
    let inside = exported::serve(site().layer(sorta_next::compression()), dir.path());
    let outside = exported::serve(site(), dir.path()).layer(sorta_next::compression());
    for router in [inside, outside] {
        let (_, headers, body) = raw(&router, request(Method::GET, "/about", &[("accept-encoding", "br, gzip")])).await;
        assert_eq!(headers[header::CONTENT_ENCODING], "br");
        assert_eq!(&body[..], &br[..]);
        // The HTML file, to a client that accepts neither stored encoding: the layer must
        // leave it alone too.
        let (_, headers, body) = raw(&router, request(Method::GET, "/about", &[("accept-encoding", "deflate")])).await;
        assert!(headers.get(header::CONTENT_ENCODING).is_none());
        assert_eq!(&body[..], &html[..]);
    }
}

#[tokio::test]
async fn dynamic_responses_are_compressed_at_quality_4_unless_told_otherwise() {
    let rendered = testing::get(&site(), "/dynamic").await.text();
    let accept = [("accept-encoding", "br, gzip")];
    let size_at = async |layer: Router| {
        let (_, headers, body) = raw(&layer, request(Method::GET, "/dynamic", &accept)).await;
        assert_eq!(headers[header::CONTENT_ENCODING], "br");
        assert_eq!(headers[header::VARY], "accept-encoding");
        assert_eq!(unbrotli(&body), rendered);
        body.len()
    };
    let default = size_at(site().layer(sorta_next::compression())).await;
    let explicit = size_at(site().layer(sorta_next::compression_level(4))).await;
    let fastest = size_at(site().layer(sorta_next::compression_level(0))).await;
    let best = size_at(site().layer(sorta_next::compression_level(11))).await;
    assert_eq!(default, explicit, "compression() is compression_level(4)");
    assert!(fastest > default && default > best, "{fastest} > {default} > {best}");
    assert_eq!(size_at(site().layer(sorta_next::compression_level(200))).await, best, "above 11 is 11");

    let router = site().layer(sorta_next::compression());
    let (_, headers, body) = raw(&router, request(Method::GET, "/dynamic", &[("accept-encoding", "gzip")])).await;
    assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
    assert_eq!(ungzip(&body), rendered);
}

#[tokio::test]
async fn dynamic_responses_are_untouched_without_accept_encoding() {
    let router = site().layer(sorta_next::compression());
    let rendered = testing::get(&site(), "/dynamic").await.text();
    for headers in [&[][..], &[("accept-encoding", "identity")][..], &[("accept-encoding", "deflate")][..]] {
        let (status, response_headers, body) = raw(&router, request(Method::GET, "/dynamic", headers)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(response_headers.get(header::CONTENT_ENCODING).is_none(), "{headers:?}");
        assert_eq!(std::str::from_utf8(&body).unwrap(), rendered);
    }
}

// --- caching headers: the site's own layer covers rendered and exported pages alike ---

#[tokio::test]
async fn a_site_cache_control_layer_covers_rendered_and_exported_pages() {
    use axum::http::HeaderValue;
    use tower_http::set_header::SetResponseHeaderLayer;

    let dir = exported_site().await;
    // The two lines a site adds, outermost, after `exported::serve`:
    let router = exported::serve(site().layer(sorta_next::compression()), dir.path()).layer(
        SetResponseHeaderLayer::if_not_present(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300")),
    );
    for path in ["/about", "/dynamic"] {
        let (_, headers, _) = raw(&router, request(Method::GET, path, &[("accept-encoding", "br")])).await;
        assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=300", "{path}");
    }
    assert!(raw(&router, request(Method::GET, "/about", &[])).await.1.contains_key(header::ETAG), "exported");
    assert!(!raw(&router, request(Method::GET, "/dynamic", &[])).await.1.contains_key(header::ETAG), "rendered");
}

#[tokio::test]
async fn if_modified_since_is_304_unless_the_file_is_newer_or_if_none_match_disagrees() {
    let dir = exported_site().await;
    let router = exported::serve(site(), dir.path());
    let (_, headers, _) = raw(&router, request(Method::GET, "/about", &[])).await;
    let modified = headers[header::LAST_MODIFIED].to_str().unwrap().to_owned();
    let (status, headers, body) =
        raw(&router, request(Method::GET, "/about", &[("if-modified-since", &modified)])).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_eq!(headers[header::LAST_MODIFIED], modified.as_str());

    let earlier =
        httpdate::fmt_http_date(httpdate::parse_http_date(&modified).unwrap() - std::time::Duration::from_secs(60));
    let (status, ..) = raw(&router, request(Method::GET, "/about", &[("if-modified-since", &earlier)])).await;
    assert_eq!(status, StatusCode::OK, "the file is newer");

    // If-None-Match wins over If-Modified-Since (RFC 9110).
    let (status, ..) = raw(
        &router,
        request(Method::GET, "/about", &[("if-modified-since", &modified), ("if-none-match", "\"other\"")]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, ..) = raw(&router, request(Method::GET, "/about", &[("if-modified-since", "garbage")])).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn compression_never_touches_media() {
    let body = "x".repeat(4096);
    let mut router = Router::new();
    for (path, content_type) in [
        ("/v", "video/mp4"),
        ("/a", "audio/mpeg"),
        ("/i", "image/png"),
        ("/f", "font/woff2"),
        ("/t", "text/plain; charset=utf-8"),
    ] {
        let body = body.clone();
        router = router.route(path, get(move || async move { ([(header::CONTENT_TYPE, content_type)], body) }));
    }
    let router = router.layer(sorta_next::compression());
    for path in ["/v", "/a", "/i", "/f"] {
        let (_, headers, bytes) = raw(&router, request(Method::GET, path, &[("accept-encoding", "br, gzip")])).await;
        assert!(headers.get(header::CONTENT_ENCODING).is_none(), "{path}");
        assert_eq!(bytes.len(), 4096, "{path}");
    }
    let (_, headers, _) = raw(&router, request(Method::GET, "/t", &[("accept-encoding", "br, gzip")])).await;
    assert_eq!(headers[header::CONTENT_ENCODING], "br", "text is still compressed");
}

#[tokio::test]
async fn exported_pages_keep_their_strong_tags_and_rendered_pages_get_weak_ones() {
    let dir = exported_site().await;
    // `__private::app` is what the generated `app::router()` adds: the rendered pages' validator.
    let router = exported::serve(sorta_next::__private::app(site()), dir.path());
    let tag = |headers: &HeaderMap| headers[header::ETAG].to_str().unwrap().to_owned();
    let (_, exported, _) = raw(&router, request(Method::GET, "/about", &[])).await;
    assert!(tag(&exported).starts_with('"'), "strong, from the file: {}", tag(&exported));
    let (_, rendered, _) = raw(&router, request(Method::GET, "/dynamic", &[])).await;
    assert!(tag(&rendered).starts_with("W/\""), "weak, from the HTML: {}", tag(&rendered));
    let (status, ..) = raw(&router, request(Method::GET, "/dynamic", &[("if-none-match", &tag(&rendered))])).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
}
