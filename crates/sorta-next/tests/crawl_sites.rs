//! The two shapes real sites use `Crawl::install` in, mirrored (pages, layers and merges in the
//! same order), so a change to `install` cannot break them unseen.

mod support;

use std::{fs, sync::Arc};

use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::{any_service, get},
};
use sorta_next::{Layout, Markup, Meta, Page, crawl::Crawl, export, exported, testing};
use support::{doc, html, raw};
use tower::ServiceExt as _;
use tower_http::services::ServeDir;

fn layout(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<!DOCTYPE html><title>{}</title>{}", meta.title, html(children)))
}
async fn home() -> Page {
    Page::new("Home", raw("home")).prerender()
}
async fn privacy() -> Page {
    Page::new("Privacy", raw("privacy")).prerender()
}
async fn manage() -> Page {
    Page::new("Manage", raw("manage")).noindex()
}

const PAGES: &[&str] = &["/", "/manage", "/privacy"];
const ORIGIN: &str = "https://example.com";

fn pages() -> Router {
    let router = Router::new().route("/", get(home)).route("/privacy", get(privacy)).route("/manage", get(manage));
    sorta_next::__private::with_layout(router, layout)
}

/// A folder of static files, with a favicon in it.
fn static_dir() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("favicon.ico"), "icon").unwrap();
    dir
}

/// A calendar-style site: the pages are the fallback of a `ServeDir` of static files, the
/// crawl routes are installed on that, and extra routes keep the old sitemap addresses: one
/// asks the router for `/sitemap.xml`, one redirects. Then validators, then compression.
fn calendar_site(static_dir: &std::path::Path) -> Router {
    let router =
        Router::new().fallback_service(ServeDir::new(static_dir).redirect_to_trailing_slash(false).fallback(pages()));
    let crawled = Crawl::new(ORIGIN).pages(PAGES).disallow("/api/").security("security@example.com").install(router);
    let sitemap = crawled.clone();
    Router::new()
        .route(
            "/sitemap-index.xml",
            get(move |mut request: Request| async move {
                *request.uri_mut() = "/sitemap.xml".parse().unwrap();
                sitemap.oneshot(request).await.unwrap_or_else(|never| match never {})
            }),
        )
        .route(
            "/sitemap-0.xml",
            get(|| async {
                let mut moved: Response = Redirect::permanent("/sitemap-index.xml").into_response();
                moved.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400"));
                moved
            }),
        )
        .fallback_service(crawled)
        .layer(sorta_next::validators())
        .layer(sorta_next::compression())
}

/// Every header of an answer, `name: value`, sorted, so a stray one (an empty `allow`) fails.
fn headers(answer: &sorta_next::Fetched) -> Vec<String> {
    let mut all: Vec<String> =
        answer.headers.iter().map(|(name, value)| format!("{name}: {}", value.to_str().unwrap())).collect();
    all.sort();
    all
}

/// The headers of one of the framework's files, whatever the body: the type, its length and
/// its weak `ETag`, `vary` from compression, and nothing else (no `allow`).
fn assert_only_file_headers(path: &str, answer: &sorta_next::Fetched, content_type: &str) {
    let all = headers(answer);
    let names: Vec<&str> = all.iter().map(|line| line.split(':').next().unwrap()).collect();
    assert_eq!(names, ["content-length", "content-type", "etag", "vary"], "{path}: {all:?}");
    assert!(all.contains(&format!("content-type: {content_type}")), "{path}: {all:?}");
    assert!(all.iter().any(|line| line.starts_with("etag: W/\"")), "{path}: {all:?}");
}

/// A GET, a HEAD and (if the body is `stable`) a conditional GET of each file carry no stray
/// header.
async fn assert_clean(router: &Router, path: &str, content_type: &str, stable: bool) {
    let get = testing::get(router, path).await;
    assert_eq!(get.status, StatusCode::OK, "{path}");
    assert_only_file_headers(path, &get, content_type);
    let head = testing::send(router, Request::head(path).body(axum::body::Body::empty()).unwrap()).await;
    assert_eq!(head.status, StatusCode::OK, "{path}");
    assert!(!head.headers.contains_key(header::ALLOW), "HEAD {path}: {:?}", head.headers);
    if !stable {
        return; // the body changes per request (a date, a database): no 304 to compare
    }
    let tag = get.headers[header::ETAG].clone();
    let conditional = Request::get(path).header(header::IF_NONE_MATCH, tag).body(axum::body::Body::empty()).unwrap();
    let not_modified = testing::send(router, conditional).await;
    assert_eq!(not_modified.status, StatusCode::NOT_MODIFIED, "{path}");
    assert!(!not_modified.headers.contains_key(header::ALLOW), "304 {path}: {:?}", not_modified.headers);
}

#[tokio::test]
async fn calendar_shape_renders_exports_and_serves() {
    let files = static_dir();
    let router = calendar_site(files.path());

    let sitemap = testing::get(&router, "/sitemap.xml").await;
    assert_eq!(sitemap.status, StatusCode::OK);
    assert_eq!(sitemap.text().matches("<loc>").count(), 2, "not /manage: {}", sitemap.text());
    assert!(sitemap.headers.contains_key(header::ETAG));
    assert!(testing::get(&router, "/robots.txt").await.text().contains("Disallow: /api/"));
    assert!(testing::get(&router, "/.well-known/security.txt").await.text().starts_with("Contact: mailto:"));
    assert_eq!(testing::get(&router, "/favicon.ico").await.text(), "icon");
    assert_eq!(testing::get(&router, "/privacy").await.status, StatusCode::OK);
    assert_eq!(testing::get(&router, "/nothing").await.status, StatusCode::NOT_FOUND);

    assert_clean(&router, "/sitemap.xml", "application/xml; charset=utf-8", true).await;
    assert_clean(&router, "/robots.txt", "text/plain; charset=utf-8", true).await;
    assert_clean(&router, "/.well-known/security.txt", "text/plain; charset=utf-8", false).await;

    // The old address answers with the sitemap itself, never a redirect; the other moves to it.
    let index = testing::get(&router, "/sitemap-index.xml").await;
    assert_eq!(index.status, StatusCode::OK);
    assert_eq!(index.text(), sitemap.text());
    assert!(!index.headers.contains_key(header::LOCATION));
    assert!(index.headers.contains_key(header::ETAG));
    let moved = testing::get(&router, "/sitemap-0.xml").await;
    assert_eq!(moved.status, StatusCode::PERMANENT_REDIRECT);
    assert_eq!(moved.headers[header::LOCATION], "/sitemap-index.xml");

    // Exported with the old address named: robots.txt and the sitemap come with no list.
    let out = tempfile::tempdir().unwrap();
    let report = export::export(router.clone(), export::Routes::new(PAGES).file("/sitemap-index.xml"), out.path())
        .await
        .unwrap();
    let files_written: Vec<&str> =
        report.written.iter().filter(|written| written.file).map(|written| written.path.as_str()).collect();
    assert_eq!(files_written, ["/sitemap-index.xml", "/robots.txt", "/sitemap.xml"], "{report}");
    assert!(!out.path().join(".well-known").exists(), "security.txt reads the clock");

    let served = exported::serve(router, out.path());
    assert_eq!(testing::get(&served, "/sitemap-index.xml").await.text(), sitemap.text());
    assert!(testing::get(&served, "/sitemap.xml").await.headers.contains_key(header::LAST_MODIFIED));
    assert!(testing::get(&served, "/.well-known/security.txt").await.text().contains("\nExpires: 20"));
}

/// An RP-style site: the crawl routes are installed on the pages, and mounted at two paths
/// with `any_service`; the site's own `robots.txt` route sits beside them; validators wrap
/// those, the pages are merged in after, and a serving layer merges the result and then sets
/// its own `ServeDir` fallback.
#[tokio::test]
async fn rp_shape_survives_an_outer_fallback() {
    let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls = counter.clone();
    let pages = pages();
    let crawl_service = Crawl::new(ORIGIN)
        .pages(PAGES)
        .exclude(["/privacy"])
        .security("security@example.com")
        .sitemap_extra(move || {
            let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::future::ready(vec![format!("/homes-for-sale/city-{n}")])
        })
        .install(pages.clone());
    let site = Router::new()
        .route("/robots.txt", get(|| async { "User-Agent: Googlebot\nDisallow: /internal/\n" }))
        .route("/sitemap.xml", any_service(crawl_service.clone()))
        .route("/.well-known/security.txt", any_service(crawl_service))
        .layer(sorta_next::validators())
        .merge(pages);
    let files = static_dir();
    // `serving::app`: merge the pages in, then set the fallback.
    let router = Router::new()
        .merge(site)
        .fallback_service(ServeDir::new(files.path()).redirect_to_trailing_slash(false))
        .layer(sorta_next::compression());

    assert_eq!(testing::get(&router, "/privacy").await.status, StatusCode::OK, "pages answer");
    assert!(testing::get(&router, "/").await.text().contains("home"));
    assert_eq!(testing::get(&router, "/favicon.ico").await.text(), "icon", "the outer fallback serves files");
    assert_eq!(testing::get(&router, "/nothing").await.status, StatusCode::NOT_FOUND);

    assert!(testing::get(&router, "/robots.txt").await.text().contains("Googlebot"), "the site's own robots.txt");
    assert_clean(&router, "/sitemap.xml", "application/xml; charset=utf-8", false).await;
    assert_clean(&router, "/.well-known/security.txt", "text/plain; charset=utf-8", false).await;
    let first = testing::get(&router, "/sitemap.xml").await;
    let second = testing::get(&router, "/sitemap.xml").await;
    // The extra entry is asked for at every request: each answer names a different city.
    let city = |sitemap: &str| sitemap.split("city-").nth(1).and_then(|rest| rest.split('<').next().map(str::to_owned));
    let (first_city, second_city) = (city(&first.text()).unwrap(), city(&second.text()).unwrap());
    assert_ne!(first_city, second_city, "read per request: {} {}", first.text(), second.text());
    assert!(!first.text().contains("/privacy") && !first.text().contains("/manage"), "{}", first.text());
    assert!(first.headers.contains_key(header::ETAG), "validators cover the mounted routes");
    let security = testing::get(&router, "/.well-known/security.txt").await;
    assert!(security.text().starts_with("Contact: mailto:security@example.com\nExpires: 20"));
}
