use std::io::Read;

use axum::{
    Router,
    extract::Request,
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use sorta_next::{Page, crawl::Crawl, elements as hypertext_elements, export, exported, fetch, prelude::rsx};
use tower_http::services::{ServeDir, ServeFile};

const FALLBACK: &str = "<!doctype html><title>Example</title><h1>Example page not found</h1>";
const HTML: [(header::HeaderName, &str); 1] = [(header::CONTENT_TYPE, "text/html; charset=utf-8")];

fn aliased_site(prerender: bool, alias_body: String, fallback_body: String) -> Router {
    Router::new()
        .route(
            "/404.html",
            get(move || async move {
                if prerender {
                    (axum::Extension(sorta_next::Prerender), HTML, alias_body).into_response()
                } else {
                    (HTML, alias_body).into_response()
                }
            }),
        )
        .fallback(move || async move { (StatusCode::NOT_FOUND, HTML, fallback_body) })
}

#[tokio::test]
async fn the_404_can_share_an_indexed_page_and_its_compressed_files() {
    let body = "<p>Example page not found</p>".repeat(60);
    let dir = tempfile::tempdir().unwrap();
    let routes = export::Routes::new(&["/404.html"]).not_found_from_page("/missing-template", "/404.html");
    let report = export::export(aliased_site(true, body.clone(), body.clone()), routes, dir.path()).await.unwrap();
    assert!(report.not_found_bytes.is_none());
    assert!(!dir.path().join("404.html").is_file());

    let index = exported::Dir::open(dir.path()).unwrap();
    let original = index.original_file("/404.html").unwrap();
    assert_eq!(original, dir.path().join("404.html/index.html"));
    assert!(index.original_file("/missing-template").is_none());
    let mut decoded = Vec::new();
    let br = std::fs::File::open(original.with_file_name("index.html.br")).unwrap();
    brotli::Decompressor::new(br, 4096).read_to_end(&mut decoded).unwrap();
    assert_eq!(decoded, body.as_bytes());
    decoded.clear();
    let gzip = std::fs::File::open(original.with_file_name("index.html.gz")).unwrap();
    flate2::read::GzDecoder::new(gzip).read_to_end(&mut decoded).unwrap();
    assert_eq!(decoded, body.as_bytes());

    let files = ServeDir::new(dir.path()).not_found_service(ServeFile::new(original));
    let app = index.serve(Router::new().fallback_service(files));
    let direct = fetch(&app, "/404.html").await;
    let missing = fetch(&app, "/unrecognized").await;
    assert_eq!(direct.status, StatusCode::OK);
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(direct.body, missing.body);
    assert_eq!(direct.text(), body);
}

#[tokio::test]
async fn a_bad_reused_404_leaves_the_previous_export_intact() {
    let dir = tempfile::tempdir().unwrap();
    let routes = export::Routes::new(&["/404.html"]).not_found_from_page("/missing-template", "/404.html");
    let body = FALLBACK.to_owned();
    export::export(aliased_site(true, body.clone(), body.clone()), routes.clone(), dir.path()).await.unwrap();
    for (router, message) in [
        (aliased_site(true, "<h1>Different</h1>".into(), body.clone()), "HTML differs from the rendered 404"),
        (aliased_site(false, body.clone(), body), "is not a prerendered page in this export"),
    ] {
        let error = export::export(router, routes.clone(), dir.path()).await.unwrap_err();
        assert!(matches!(error, export::Error::InvalidFallback(_)));
        assert!(error.to_string().ends_with(message), "{error}");
        assert_eq!(std::fs::read_to_string(dir.path().join("404.html/index.html")).unwrap(), FALLBACK);
    }
}

#[tokio::test]
async fn a_case_conflict_with_the_reused_404_leaves_the_previous_export_intact() {
    let dir = tempfile::tempdir().unwrap();
    let routes = export::Routes::new(&["/404.html"]).not_found_from_page("/missing-template", "/404.html");
    let original = || aliased_site(true, FALLBACK.to_owned(), FALLBACK.to_owned());
    export::export(original(), routes.clone(), dir.path()).await.unwrap();
    let changed = "<p>A new branded error page</p>".to_owned();

    for (conflict, is_page) in
        [("/404.HTML", true), ("/404.HTML", false), ("/404.HTML/extra", false), ("/404.html/index.html.BR", false)]
    {
        let router = aliased_site(true, changed.clone(), changed.clone())
            .route(conflict, get(|| async { (axum::Extension(sorta_next::Prerender), HTML, "<p>Another page</p>") }));
        let plan = if is_page {
            export::Routes::new(&["/404.html", conflict]).not_found_from_page("/missing-template", "/404.html")
        } else {
            routes.clone().file(conflict)
        };
        assert!(matches!(export::export(router, plan, dir.path()).await, Err(export::Error::Clash(_))), "{conflict}");
        assert_eq!(std::fs::read_to_string(dir.path().join("404.html/index.html")).unwrap(), FALLBACK);
    }
}

fn site() -> Router {
    let pages = Router::new()
        .route("/", get(|| async { Page::new("Home", rsx! { <h1>"Home"</h1> }).prerender() }))
        .fallback(|request: Request| async move {
            if matches!(request.uri().path(), "/missing-template" | "/template") {
                assert_eq!(request.headers()[header::ACCEPT], "text/html");
                assert_eq!(request.headers()[header::ACCEPT_ENCODING], "identity");
            }
            (
                StatusCode::NOT_FOUND,
                [(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")],
                FALLBACK,
            )
        });
    Crawl::new("https://example.test").pages(&["/"]).install(pages)
}

#[tokio::test]
async fn the_fallback_artifact_is_not_a_served_url() {
    let dir = tempfile::tempdir().unwrap();
    let routes = export::Routes::new(&["/"]).not_found("/missing-template");
    let report = export::export(site(), routes, dir.path()).await.unwrap();
    assert_eq!(report.not_found_bytes, Some(FALLBACK.len()));
    assert_eq!(std::fs::read_to_string(dir.path().join("404.html")).unwrap(), FALLBACK);
    assert!(!report.written.iter().any(|entry| entry.path.contains("404") || entry.path == "/missing-template"));
    assert!(!std::fs::read_to_string(dir.path().join("sitemap.xml")).unwrap().contains("404"));

    let dir_index = exported::Dir::open(dir.path()).unwrap();
    assert_eq!(dir_index.paths(), ["/", "/robots.txt", "/sitemap.xml"]);
    let served_export = dir_index.serve(Router::new());
    assert_eq!(fetch(&served_export, "/404.html").await.status, StatusCode::NOT_FOUND);

    let files = ServeDir::new(dir.path()).not_found_service(ServeFile::new(dir.path().join("404.html")));
    let api = Router::new().fallback(|| async { (StatusCode::NOT_FOUND, axum::Json("not found")) });
    let app = Router::new().nest("/api", api).fallback_service(files);
    let missing = fetch(&app, "/unknown-browser-url").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.text(), FALLBACK);
    let api = fetch(&app, "/api/unknown").await;
    assert_eq!(api.status, StatusCode::NOT_FOUND);
    assert_eq!(api.headers[header::CONTENT_TYPE], "application/json");
    assert_eq!(api.text(), "\"not found\"");
}

#[tokio::test]
async fn the_fallback_is_rendered_fresh_even_with_an_active_export() {
    let dir = tempfile::tempdir().unwrap();
    let old = Router::new().route("/template", get(|| async { (HTML, "<h1>Old</h1>") }));
    export::export(old, export::Routes::new(&[]).file("/template"), dir.path()).await.unwrap();
    let active = exported::serve(site(), dir.path());
    assert_eq!(fetch(&active, "/template").await.status, StatusCode::OK);
    let new = export::Routes::new(&["/"]).not_found("/template");
    export::export(active, new, dir.path()).await.unwrap();
    assert_eq!(std::fs::read_to_string(dir.path().join("404.html")).unwrap(), FALLBACK);
    assert!(!exported::Dir::open(dir.path()).unwrap().paths().contains(&"/template".into()));
}

#[tokio::test]
async fn an_invalid_or_conflicting_fallback_leaves_the_previous_export_intact() {
    let dir = tempfile::tempdir().unwrap();
    let routes = export::Routes::new(&["/"]).not_found("/missing-template");
    export::export(site(), routes.clone(), dir.path()).await.unwrap();
    let index = dir.path().join("index.html");
    let original = std::fs::read(&index).unwrap();
    let broken = Router::new()
        .route("/missing-template", get(|| async { (StatusCode::NOT_FOUND, axum::Json("not HTML")).into_response() }));
    let error = export::export(broken, routes.clone(), dir.path()).await.unwrap_err();
    assert!(matches!(error, export::Error::InvalidFallback(_)));
    assert_eq!(error.to_string(), "404 fallback: /missing-template: expected Content-Type text/html");

    for conflict in
        [routes.clone().file("/404.html"), export::Routes::new(&["/404.HTML/child"]).not_found("/missing-template")]
    {
        assert!(matches!(export::export(site(), conflict, dir.path()).await, Err(export::Error::Clash(_))));
    }
    assert_eq!(std::fs::read(&index).unwrap(), original);
    assert_eq!(std::fs::read_to_string(dir.path().join("404.html")).unwrap(), FALLBACK);

    let ordinary = export::Routes::new(&[]).file("/missing-template");
    let router = Router::new().fallback(|| async { (StatusCode::NOT_FOUND, HTML, FALLBACK) });
    assert!(matches!(
        export::export(router, ordinary, dir.path()).await,
        Err(export::Error::Status { status: StatusCode::NOT_FOUND, file: true, .. })
    ));
}
