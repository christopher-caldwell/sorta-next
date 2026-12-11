//! The site as a whole, through its real router, in-process. Each page's HTML is a snapshot
//! (`src/snapshots/`): accept an intended change with `INSTA_UPDATE=always cargo test`.
//! The stylesheet's and scripts' hashed URLs are written `/styles.HASH.css` and
//! `/scripts.HASH/` in them, so editing the CSS or a script (or a release build, which
//! minifies the CSS) does not change every page's snapshot.

use axum::http::{StatusCode, header};
use sorta_next::testing::{get, internal_links, pretty};

/// Every HTML page, with its snapshot name and expected status.
const PAGES: [(&str, &str, StatusCode); 5] = [
    ("/", "index", StatusCode::OK),
    ("/manage", "manage", StatusCode::OK),
    ("/privacy", "privacy", StatusCode::OK),
    ("/sms-terms", "sms_terms", StatusCode::OK),
    ("/no-such-page", "not_found", StatusCode::NOT_FOUND),
];

#[tokio::test]
async fn pages_render() {
    let router = crate::router();
    for (path, name, status) in PAGES {
        let page = get(&router, path).await;
        assert_eq!(page.status, status, "{path}");
        assert_eq!(page.headers[header::CONTENT_TYPE], "text/html; charset=utf-8", "{path}");
        let body = page
            .text()
            .replace(crate::styles::HREF, "/styles.HASH.css")
            .replace(crate::scripts::PREFIX, "/scripts.HASH");
        insta::assert_snapshot!(name, pretty(&body));
    }
}

#[tokio::test]
async fn stylesheet_is_served_at_its_hashed_url() {
    let router = crate::router();
    let href = crate::styles::HREF;
    assert!(
        href.starts_with("/styles.") && href.ends_with(".css") && href.len() == "/styles..css".len() + 10,
        "{href}"
    );
    let css = get(&router, href).await;
    assert_eq!(css.status, StatusCode::OK);
    assert_eq!(css.headers[header::CONTENT_TYPE], "text/css; charset=utf-8");
    assert_eq!(css.headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    assert!(css.headers.contains_key(header::ETAG));
    assert_eq!(css.text(), crate::styles::CSS);
    assert!(css.text().contains(".logo-lockup"));
    // Every page links it.
    for (path, _, _) in PAGES {
        assert!(internal_links(&get(&router, path).await.text()).iter().any(|link| link == href), "{path}");
    }
}

/// The scripts are embedded from scripts/ under one hashed prefix, precompressed, and loaded
/// by the two pages that need them. `booking.js` and `manage.js` import `./picker.js`.
#[tokio::test]
async fn scripts_are_served_precompressed_under_one_hashed_prefix() {
    use axum::{body::Body, http::Request};
    let router = crate::router();
    for (script, page) in [(crate::scripts::BOOKING, "/"), (crate::scripts::MANAGE, "/manage")] {
        assert!(script.starts_with(crate::scripts::PREFIX), "{script}");
        assert!(internal_links(&get(&router, page).await.text()).iter().any(|link| link == script), "{page}");
    }
    let picker = format!("{}/picker.js", crate::scripts::PREFIX);
    assert_eq!(picker, crate::scripts::PICKER);
    let request =
        Request::get(crate::scripts::BOOKING).header(header::ACCEPT_ENCODING, "br").body(Body::empty()).unwrap();
    let booking = sorta_next::testing::send(&router, request).await;
    assert_eq!(booking.headers[header::CONTENT_TYPE], "text/javascript; charset=utf-8");
    assert_eq!(booking.headers[header::CONTENT_ENCODING], "br");
    assert_eq!(booking.headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    assert!(get(&router, crate::scripts::BOOKING).await.text().contains(r#"from"./picker.js""#));
}

/// The sitemap recipe (CONVENTIONS, "Sitemaps"): every page without a parameter is listed or
/// deliberately unlisted, never both, and everything listed is a page.
#[test]
fn every_fixed_page_is_listed_or_unlisted() {
    use crate::sitemap::{LISTED, UNLISTED};
    let listed: Vec<&str> = LISTED.iter().map(|entry| entry.path).collect();
    for path in crate::app::FIXED_PATHS {
        let decided = listed.contains(path) as u8 + UNLISTED.contains(path) as u8;
        assert_eq!(decided, 1, "{path}: put it in exactly one of sitemap::LISTED and sitemap::UNLISTED");
    }
    for path in listed.iter().chain(UNLISTED) {
        assert!(crate::app::FIXED_PATHS.contains(path), "{path} is in the sitemap tables but is not a page");
    }
}

#[tokio::test]
async fn sitemap_xml() {
    let sitemap = get(&crate::router(), "/sitemap.xml").await;
    assert_eq!(sitemap.status, StatusCode::OK);
    assert_eq!(sitemap.headers[header::CONTENT_TYPE], "application/xml; charset=utf-8");
    insta::assert_snapshot!("sitemap", sitemap.text());
}

#[tokio::test]
async fn robots_txt() {
    let robots = get(&crate::router(), "/robots.txt").await;
    assert_eq!(robots.status, StatusCode::OK);
    assert_eq!(robots.headers[header::CONTENT_TYPE], "text/plain; charset=utf-8");
    insta::assert_snapshot!("robots", robots.text());
}

#[tokio::test]
async fn trailing_slash_is_not_found() {
    let page = get(&crate::router(), "/privacy/").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
}

/// Every internal URL on every HTML page resolves through the router.
#[tokio::test]
async fn internal_links_resolve() {
    let router = crate::router();
    let mut broken = Vec::new();
    let mut checked = 0;
    for (path, _, _) in PAGES {
        let page = get(&router, path).await;
        for link in internal_links(&page.text()) {
            checked += 1;
            let status = get(&router, &link).await.status;
            if status.as_u16() >= 400 {
                broken.push(format!("{path} -> {link}: {status}"));
            }
        }
    }
    assert!(checked > 20, "only {checked} links found; is internal_links working?");
    assert!(broken.is_empty(), "broken links:\n{}", broken.join("\n"));
}

/// The four content pages are `.prerender()`: exported, then answered from the files.
#[tokio::test]
async fn content_pages_are_exported_and_served_from_files() {
    assert_eq!(crate::app::FIXED_PATHS, ["/", "/manage", "/privacy", "/sms-terms"]);
    let dir = tempfile::tempdir().unwrap();
    let report = sorta_next::export::export(crate::site(), crate::export_routes(), dir.path()).await.unwrap();
    assert_eq!(report.written.len(), 6, "four pages and two files:\n{report}");
    assert!(report.skipped.is_empty(), "{report}");

    let router = sorta_next::exported::serve(crate::site(), dir.path());
    for path in crate::app::FIXED_PATHS {
        let file = get(&router, path).await;
        assert_eq!(file.status, StatusCode::OK, "{path}");
        assert!(file.headers.contains_key(header::ETAG), "{path} answered from the file");
        assert_eq!(file.text(), get(&crate::router(), path).await.text(), "{path}");
    }
    // The text routes are answered from files too, with the same bytes and content type.
    for path in ["/robots.txt", "/sitemap.xml"] {
        let file = get(&router, path).await;
        let rendered = get(&crate::router(), path).await;
        assert_eq!(file.text(), rendered.text(), "{path}");
        assert_eq!(file.headers[header::CONTENT_TYPE], rendered.headers[header::CONTENT_TYPE], "{path}");
        assert!(file.headers.contains_key(header::LAST_MODIFIED), "{path} answered from the file");
        assert!(rendered.headers[header::ETAG].to_str().unwrap().starts_with("W/"), "{path} validated by the layer");
    }
    // Everything else still goes to the router.
    assert_eq!(get(&router, "/no-such-page").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rendered_pages_are_compressed_when_the_client_accepts_it() {
    use axum::{body::Body, http::Request};
    let request = Request::get("/privacy").header(header::ACCEPT_ENCODING, "gzip").body(Body::empty()).unwrap();
    let page = sorta_next::testing::send(&crate::router(), request).await;
    assert_eq!(page.headers[header::CONTENT_ENCODING], "gzip");
    assert_eq!(get(&crate::router(), "/privacy").await.headers.get(header::CONTENT_ENCODING), None);
}

/// Render time of `/` through the whole router (handler, layouts, validator, compression
/// layer without `Accept-Encoding`), against the cost of hashing its HTML alone. Run with
/// `cargo test --release -p calendar bench_ -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "a benchmark: run with --release, --ignored and --nocapture"]
async fn bench_render_through_the_router() {
    use std::{
        hash::Hasher,
        time::{Duration, Instant},
    };
    const ROUNDS: usize = 7;
    const PER_ROUND: u32 = 5_000;
    fn median(mut times: Vec<Duration>) -> Duration {
        times.sort();
        times[times.len() / 2]
    }

    let router = crate::router();
    let page = get(&router, "/").await;
    let mut render = Vec::new();
    for _ in 0..ROUNDS {
        let start = Instant::now();
        for _ in 0..PER_ROUND {
            std::hint::black_box(get(&router, "/").await);
        }
        render.push(start.elapsed() / PER_ROUND);
    }
    let mut hash = Vec::new();
    for _ in 0..ROUNDS {
        let start = Instant::now();
        for _ in 0..PER_ROUND {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            hasher.write(std::hint::black_box(page.text().as_bytes()));
            std::hint::black_box(hasher.finish());
        }
        hash.push(start.elapsed() / PER_ROUND);
    }
    println!(
        "GET / ({} B, etag: {}): {:?} per render; hashing the HTML alone: {:?}",
        page.text().len(),
        page.headers.contains_key(header::ETAG),
        median(render),
        median(hash)
    );
}
