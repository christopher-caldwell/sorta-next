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
