//! `sorta_next::crawl`: the three crawler files from site facts, and what `export` does with
//! them by default.

mod support;

use std::fs;

use axum::{Extension, Router, http::StatusCode, routing::get};
use sorta_next::{Layout, Markup, Meta, Page, Prerender, crawl::Crawl, export, exported, testing};
use support::{doc, html, raw};

fn layout(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<!DOCTYPE html><title>{}</title>{}", meta.title, html(children)))
}

async fn home() -> Page {
    Page::new("Home", raw("home")).prerender()
}
async fn about() -> Page {
    Page::new("About", raw("about")).prerender()
}
async fn manage() -> Page {
    Page::new("Manage", raw("manage")).noindex().prerender()
}
async fn header_noindex() -> Page {
    Page::new("Hidden", raw("hidden")).header("x-robots-tag", "noindex, nofollow")
}
async fn missing() -> Page {
    Page::new("Gone", raw("gone")).status(StatusCode::NOT_FOUND)
}
async fn broken() -> Page {
    Page::new("Broken", raw("broken")).status(StatusCode::INTERNAL_SERVER_ERROR)
}

const PAGES: &[&str] = &["/", "/about", "/gone", "/hidden", "/manage", "/privacy"];

fn pages() -> Router {
    let router = Router::new()
        .route("/", get(home))
        .route("/about", get(about))
        .route("/gone", get(missing))
        .route("/hidden", get(header_noindex))
        .route("/manage", get(manage))
        .route("/privacy", get(about));
    sorta_next::__private::with_layout(router, layout)
}

const ORIGIN: &str = "https://example.com/";

fn crawl() -> Crawl {
    Crawl::new(ORIGIN).pages(PAGES)
}

#[tokio::test]
async fn robots_names_the_sitemap_and_disallows_what_it_is_told() {
    let router = crawl().disallow("/api/").disallow("/internal/").install(pages());
    let robots = testing::get(&router, "/robots.txt").await;
    assert_eq!(robots.status, StatusCode::OK);
    assert_eq!(robots.headers["content-type"], "text/plain; charset=utf-8");
    assert_eq!(
        robots.text(),
        "User-agent: *\nDisallow: /api/\nDisallow: /internal/\n\nSitemap: https://example.com/sitemap.xml\n"
    );
    let open = testing::get(&crawl().install(pages()), "/robots.txt").await.text();
    assert_eq!(open, "User-agent: *\nDisallow:\n\nSitemap: https://example.com/sitemap.xml\n");
}

#[tokio::test]
async fn the_sitemap_lists_indexable_fixed_pages_only() {
    let router = crawl().exclude(["/privacy"]).install(pages());
    let sitemap = testing::get(&router, "/sitemap.xml").await;
    assert_eq!(sitemap.status, StatusCode::OK);
    assert_eq!(sitemap.headers["content-type"], "application/xml; charset=utf-8");
    // Not /gone (404), /hidden (x-robots-tag), /manage (noindex), /privacy (excluded).
    assert_eq!(
        sitemap.text(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n\
         <url><loc>https://example.com/</loc></url>\n<url><loc>https://example.com/about</loc></url>\n</urlset>\n"
    );
}

#[tokio::test]
async fn a_page_that_fails_makes_the_sitemap_unavailable_not_short() {
    let router = Router::new().route("/", get(home)).route("/broken", get(broken));
    let router =
        Crawl::new(ORIGIN).pages(&["/", "/broken"]).install(sorta_next::__private::with_layout(router, layout));
    assert_eq!(testing::get(&router, "/sitemap.xml").await.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn security_txt_exists_only_when_asked_for_and_expires_in_the_future() {
    assert_eq!(
        testing::get(&crawl().install(pages()), "/.well-known/security.txt").await.status,
        StatusCode::NOT_FOUND
    );

    let router =
        crawl().security("security@example.com").security_policy("https://example.com/security").install(pages());
    let txt = testing::get(&router, "/.well-known/security.txt").await;
    assert_eq!(txt.status, StatusCode::OK);
    let text = txt.text();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "Contact: mailto:security@example.com");
    assert!(lines[1].starts_with("Expires: 20") && lines[1].ends_with('Z'), "{text}");
    assert_eq!(lines[2], "Policy: https://example.com/security");
    assert_eq!(lines[3], "Canonical: https://example.com/.well-known/security.txt");
    // A URI is kept as it is.
    let uri = crawl().security("https://example.com/report").install(pages());
    assert!(
        testing::get(&uri, "/.well-known/security.txt")
            .await
            .text()
            .starts_with("Contact: https://example.com/report\n")
    );
}

#[tokio::test]
async fn standalone_security_txt_works_without_installing_other_routes() {
    assert!(crawl().security_languages("en").security_txt().is_none());
    let router = Router::new().route(
        "/.well-known/security.txt",
        get(|| async {
            Crawl::new("https://example.com/")
                .security("mailto:security@example.com")
                .security_languages("en, es")
                .security_txt()
                .unwrap()
        }),
    );
    let txt = testing::get(&router, "/.well-known/security.txt").await;
    assert_eq!(txt.status, StatusCode::OK);
    assert_eq!(txt.headers["content-type"], "text/plain; charset=utf-8");
    assert!(txt.extensions.get::<Prerender>().is_none());
    let text = txt.text();
    assert!(text.starts_with("Contact: mailto:security@example.com\nExpires: "));
    assert!(
        text.ends_with("Z\nPreferred-Languages: en, es\nCanonical: https://example.com/.well-known/security.txt\n")
    );
}

#[test]
#[should_panic(expected = "not a language list")]
fn security_languages_cannot_insert_another_field() {
    let _ = crawl().security_languages("en\r\nContact: someone@example.com");
}

#[tokio::test]
async fn a_route_of_the_sites_own_wins() {
    async fn own_robots() -> &'static str {
        "User-agent: *\nDisallow: /everything\n"
    }
    let router = pages().route("/robots.txt", get(own_robots));
    let router = crawl().security("a@example.com").install(router);
    assert_eq!(testing::get(&router, "/robots.txt").await.text(), "User-agent: *\nDisallow: /everything\n");
    // The others are still the framework's, and the site's pages are untouched.
    assert!(testing::get(&router, "/sitemap.xml").await.text().contains("<urlset"));
    assert!(testing::get(&router, "/about").await.text().contains("about"));
    assert_eq!(testing::get(&router, "/nothing").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn extra_sitemap_entries_are_read_per_request() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let router = Crawl::new(ORIGIN)
        .pages(&["/", "/about"])
        .sitemap_extra(move || {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            async move { vec![format!("/listings/{n}"), "/about".into(), "no-slash".into(), "/a&b".into()] }
        })
        .install(pages());
    let first = testing::get(&router, "/sitemap.xml").await.text();
    let second = testing::get(&router, "/sitemap.xml").await.text();
    assert!(first.contains("<loc>https://example.com/listings/0</loc>"), "{first}");
    assert!(second.contains("<loc>https://example.com/listings/1</loc>"), "{second}");
    assert!(!second.contains("listings/0"));
    assert_eq!(first.matches("/about<").count(), 1, "a listed page is not repeated: {first}");
    assert!(first.contains("/a&amp;b<") && !first.contains("no-slash"), "{first}");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn head_is_answered_without_a_body() {
    let router = crawl().install(pages());
    let request = axum::http::Request::head("/robots.txt").body(axum::body::Body::empty()).unwrap();
    let head = testing::send(&router, request).await;
    assert_eq!(head.status, StatusCode::OK);
    assert!(head.body.is_empty());
}

/// What the default export wrote under `dir`, sorted.
fn written(dir: &std::path::Path) -> Vec<String> {
    let mut names = Vec::new();
    fn walk(dir: &std::path::Path, base: &std::path::Path, names: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, base, names);
            } else {
                let name = path.strip_prefix(base).unwrap().to_string_lossy().into_owned();
                if !name.ends_with(".br") && !name.ends_with(".gz") && !name.starts_with('.') {
                    names.push(name);
                }
            }
        }
    }
    walk(dir, dir, &mut names);
    names.sort();
    names
}

#[tokio::test]
async fn the_default_export_writes_robots_and_the_sitemap_but_not_security_txt() {
    let router = crawl().disallow("/api/").security("a@example.com").install(pages());
    let dir = tempfile::tempdir().unwrap();
    // Nothing is named but the pages.
    let report = export::export(router.clone(), PAGES, dir.path()).await.unwrap();
    let files: Vec<&str> =
        report.written.iter().filter(|written| written.file).map(|written| written.path.as_str()).collect();
    assert_eq!(files, ["/robots.txt", "/sitemap.xml"], "{report}");
    assert_eq!(
        written(dir.path()),
        ["about/index.html", "index.html", "manage/index.html", "privacy/index.html", "robots.txt", "sitemap.xml"],
        "security.txt reads the clock, so it is not written"
    );

    // Served from the files, with the type the route gave; security.txt still rendered.
    let served = exported::serve(router, dir.path());
    let sitemap = testing::get(&served, "/sitemap.xml").await;
    assert_eq!(sitemap.headers["content-type"], "application/xml; charset=utf-8");
    assert!(sitemap.headers.contains_key("last-modified"), "answered from the file");
    assert!(testing::get(&served, "/robots.txt").await.headers.contains_key("last-modified"));
    let security = testing::get(&served, "/.well-known/security.txt").await;
    assert_eq!(security.status, StatusCode::OK);
    assert!(!security.headers.contains_key("last-modified"), "rendered per request");
}

#[tokio::test]
async fn a_sitemap_with_extra_entries_is_not_frozen_by_export() {
    let router = Crawl::new(ORIGIN)
        .pages(&["/", "/about"])
        .sitemap_extra(|| async { vec!["/listings/1".to_owned()] })
        .install(pages());
    let dir = tempfile::tempdir().unwrap();
    export::export(router.clone(), ["/", "/about"].as_slice(), dir.path()).await.unwrap();
    assert_eq!(written(dir.path()), ["about/index.html", "index.html", "robots.txt"]);
    let served = exported::serve(router, dir.path());
    let sitemap = testing::get(&served, "/sitemap.xml").await;
    assert!(sitemap.text().contains("/listings/1"));
    assert!(!sitemap.headers.contains_key("last-modified"));
}

#[tokio::test]
async fn a_failing_page_fails_the_export_instead_of_dropping_the_sitemap() {
    let router = Router::new().route("/", get(home)).route("/broken", get(broken));
    let router =
        Crawl::new(ORIGIN).pages(&["/", "/broken"]).install(sorta_next::__private::with_layout(router, layout));
    let dir = tempfile::tempdir().unwrap();
    let error = export::export(router, ["/"].as_slice(), dir.path()).await.unwrap_err();
    assert!(matches!(error, export::Error::Status { ref path, .. } if path == "/sitemap.xml"), "{error}");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn a_sites_own_route_is_written_when_it_marks_itself_and_named_files_still_work() {
    async fn own_robots() -> (Extension<Prerender>, &'static str) {
        (Extension(Prerender), "User-agent: *\nDisallow: /mine\n")
    }
    async fn own_sitemap() -> &'static str {
        "<urlset/>"
    }
    let router = pages().route("/robots.txt", get(own_robots)).route("/sitemap.xml", get(own_sitemap));
    let dir = tempfile::tempdir().unwrap();
    // Marked: written without being named. Unmarked: left rendered per request ...
    export::export(router.clone(), PAGES, dir.path()).await.unwrap();
    assert_eq!(fs::read_to_string(dir.path().join("robots.txt")).unwrap(), "User-agent: *\nDisallow: /mine\n");
    assert!(!dir.path().join("sitemap.xml").exists());
    // ... unless named, as in 0.0.2.
    let routes = export::Routes::new(PAGES).file("/sitemap.xml");
    export::export(router, routes, dir.path()).await.unwrap();
    assert_eq!(fs::read_to_string(dir.path().join("sitemap.xml")).unwrap(), "<urlset/>");
}

#[tokio::test]
async fn a_site_with_no_crawler_routes_exports_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let report = export::export(pages(), PAGES, dir.path()).await.unwrap();
    assert!(report.written.iter().all(|written| !written.file), "{report}");
}

#[tokio::test]
async fn installed_then_merged_into_a_router_with_a_fallback_pages_still_answer() {
    let installed = crawl().disallow("/api/").security("a@example.com").install(pages());
    // As a site's serving code does: merge, then set the outer fallback (a ServeDir, say).
    let outer = Router::new().merge(installed).fallback(|| async { "outer fallback" });
    assert_eq!(testing::get(&outer, "/about").await.status, StatusCode::OK);
    assert!(testing::get(&outer, "/about").await.text().contains("about"));
    assert!(testing::get(&outer, "/robots.txt").await.text().contains("Disallow: /api/"));
    assert!(testing::get(&outer, "/sitemap.xml").await.text().contains("<urlset"));
    assert!(testing::get(&outer, "/.well-known/security.txt").await.text().starts_with("Contact:"));
    assert_eq!(testing::get(&outer, "/nothing").await.text(), "outer fallback");
}

#[tokio::test]
async fn install_leaves_a_get_route_a_file_fallback_and_other_methods_alone() {
    use tower_http::services::ServeDir;
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("robots.txt"), "from the folder\n").unwrap();
    // The site's robots.txt is a file in a ServeDir that is the router's fallback.
    let router = crawl().install(pages().fallback_service(ServeDir::new(dir.path())));
    assert_eq!(testing::get(&router, "/robots.txt").await.text(), "from the folder\n");
    assert!(testing::get(&router, "/sitemap.xml").await.text().contains("<urlset"));

    // A POST to a path the framework answers is not a GET.
    let post = axum::http::Request::post("/sitemap.xml").body(axum::body::Body::empty()).unwrap();
    assert_ne!(testing::send(&router, post).await.status, StatusCode::OK);
}

#[test]
#[should_panic(expected = "already has a route_service or nest_service at /robots.txt")]
fn a_route_service_at_a_crawl_path_fails_at_startup_saying_what_to_do() {
    use tower_http::services::ServeFile;
    let router = pages().route_service("/robots.txt", ServeFile::new("robots.txt"));
    let _ = crawl().install(router);
}

/// A layer wraps what is in the router when `.layer` is called. A site's own robots.txt has an
/// `ETag` from `validators()` when the layer is added after the crawl routes and everything
/// else are in; routes merged in afterwards have none.
#[tokio::test]
async fn validators_cover_the_files_when_the_layer_comes_last() {
    async fn own_robots() -> &'static str {
        "User-agent: *\nDisallow: /mine\n"
    }
    let router = pages().route("/robots.txt", get(own_robots));
    let covered = crawl().install(router.clone()).layer(sorta_next::validators());
    for path in ["/robots.txt", "/sitemap.xml"] {
        let answer = testing::get(&covered, path).await;
        assert!(answer.headers["etag"].to_str().unwrap().starts_with("W/"), "{path}: {:?}", answer.headers);
    }
    let conditional = |path: &str, tag: &axum::http::HeaderValue| {
        axum::http::Request::get(path.to_owned()).header("if-none-match", tag).body(axum::body::Body::empty()).unwrap()
    };
    let tag = testing::get(&covered, "/robots.txt").await.headers["etag"].clone();
    assert_eq!(testing::send(&covered, conditional("/robots.txt", &tag)).await.status, StatusCode::NOT_MODIFIED);

    // The layer first, the site's routes merged in after it: they are outside it.
    let late = Router::new()
        .route("/sitemap.xml", axum::routing::any_service(crawl().install(router.clone())))
        .layer(sorta_next::validators())
        .merge(router);
    assert!(!testing::get(&late, "/robots.txt").await.headers.contains_key("etag"));
}

#[tokio::test]
async fn a_failed_scan_is_retried_and_concurrent_requests_share_the_retry() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::SeqCst},
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let pages = Router::new().route(
        "/",
        get(move || {
            let n = counter.fetch_add(1, SeqCst);
            async move {
                tokio::task::yield_now().await;
                if n == 0 { StatusCode::SERVICE_UNAVAILABLE } else { StatusCode::OK }
            }
        }),
    );
    let router = Crawl::new(ORIGIN).pages(&["/"]).install(pages);
    let sitemap = || testing::get(&router, "/sitemap.xml");
    assert_eq!(sitemap().await.status, StatusCode::SERVICE_UNAVAILABLE);
    let (first, second) = tokio::join!(sitemap(), sitemap());
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(second.body, first.body);
    assert_eq!(calls.load(SeqCst), 2);
}
