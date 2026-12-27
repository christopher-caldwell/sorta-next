//! The recipe in CONVENTIONS, "A page as bytes at startup": pages that need the app's state
//! are rendered once after `with_state`, and the bytes go to the layer that sends them as
//! that layer's own state. Nothing is filled in later (no `OnceLock`, no second phase).

mod support;

use std::sync::Arc;
use support::{doc, html, raw};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::get,
};
use sorta_next::{
    Layout, Markup, Meta, Page,
    prelude::{hypertext_elements, rsx_borrow},
    testing,
};

/// What the pages read. It holds no rendered page.
struct Site {
    name: &'static str,
}

type AppState = Arc<Site>;

fn layout(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<html><title>{}</title><main>{}</main></html>", meta.title, html(children)))
}

/// Stands in for `app::router()`: a page at `/too-many-requests` that reads the state.
fn app_router() -> Router<AppState> {
    let too_many = |State(site): State<AppState>| async move {
        Page::new("Slow down", rsx_borrow! { <p>(site.name) " needs a minute."</p> })
            .status(StatusCode::TOO_MANY_REQUESTS)
            .header(header::CACHE_CONTROL, "no-store")
    };
    sorta_next::__private::app(sorta_next::__private::with_layout(
        Router::new()
            .route("/", get(|| async { Page::new("Home", raw("<p>hi</p>")) }))
            .route("/too-many-requests", get(too_many)),
        layout,
    ))
}

/// A limiter that refuses every request carrying `x-over-limit`, with the page as bytes.
async fn limit(State(page): State<Bytes>, request: Request, next: Next) -> Response {
    if request.headers().contains_key("x-over-limit") {
        let html = [(header::CONTENT_TYPE, "text/html; charset=utf-8")];
        return (StatusCode::TOO_MANY_REQUESTS, html, page).into_response();
    }
    next.run(request).await
}

/// `main.rs`'s `site()`, as the recipe writes it.
async fn site(state: AppState) -> Router {
    let pages = app_router().with_state(state);
    let too_many = sorta_next::fetch_html(&pages, "/too-many-requests", StatusCode::TOO_MANY_REQUESTS).await.unwrap();
    pages.layer(from_fn_with_state(too_many, limit))
}

#[tokio::test]
async fn startup_pages_go_to_their_layer_not_into_the_state() {
    let router = site(Arc::new(Site { name: "Example" })).await;

    let request = Request::get("/").header("x-over-limit", "1").body(Body::empty()).unwrap();
    let limited = testing::send(&router, request).await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.body, "<html><title>Slow down</title><main><p>Example needs a minute.</p></main></html>");

    assert_eq!(testing::get(&router, "/").await.status, StatusCode::OK);
}

#[tokio::test]
async fn fetch_request_sends_headers_so_a_page_that_negotiates_answers_as_for_a_visitor() {
    use axum::{
        body::Body,
        http::{HeaderMap, Request, StatusCode, header},
        response::IntoResponse,
    };
    // A fallback that answers JSON to a client that asks for it, as a site's 404 may.
    let router = Router::new().fallback(|headers: HeaderMap| async move {
        match headers.get(header::ACCEPT).and_then(|value| value.to_str().ok()) {
            Some("application/json") => {
                (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "application/json")], "{\"error\":\"not found\"}")
                    .into_response()
            }
            Some("text/html") => {
                assert_eq!(headers[header::ACCEPT_ENCODING], "identity");
                (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "text/html")], "<h1>Branded 404</h1>").into_response()
            }
            _ => (StatusCode::NOT_FOUND, "not found").into_response(),
        }
    });
    let plain = sorta_next::fetch(&router, "/x").await;
    assert_eq!(plain.text(), "not found");
    let request = Request::get("/x").header(header::ACCEPT, "application/json").body(Body::empty()).unwrap();
    let json = sorta_next::fetch_request(&router, request).await;
    assert_eq!((json.status, json.text().as_str()), (StatusCode::NOT_FOUND, "{\"error\":\"not found\"}"));
    assert_eq!(json.headers[header::CONTENT_TYPE], "application/json");
    let html = sorta_next::fetch_html(&router, "/x", StatusCode::NOT_FOUND).await.unwrap();
    assert_eq!(html, "<h1>Branded 404</h1>");
}

#[tokio::test]
async fn checked_html_reports_unusable_templates_by_path() {
    const HTML: [(header::HeaderName, &str); 1] = [(header::CONTENT_TYPE, "text/html; charset=utf-8")];
    let router = Router::new()
        .route(
            "/template",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "Text/HTML; charset=UTF-8"), (header::CONTENT_ENCODING, "Identity")],
                    "<h1>Slow down</h1>",
                )
            }),
        )
        .route("/status", get(|| async { (StatusCode::NOT_FOUND, HTML, "<h1>Wrong status</h1>") }))
        .route("/redirect", get(|| async { axum::response::Redirect::temporary("/template") }))
        .route("/not-html", get(|| async { ([(header::CONTENT_TYPE, "text/htmlx")], "Not HTML") }))
        .route("/empty", get(|| async { (HTML, " \t\n") }))
        .route(
            "/encoded",
            get(|| async {
                ([(header::CONTENT_TYPE, "text/html"), (header::CONTENT_ENCODING, "identity, gzip")], "encoded")
            }),
        )
        .route(
            "/broken",
            get(|| async {
                let failed =
                    futures_util::stream::once(async { Err::<Bytes, _>(std::io::Error::other("read failed")) });
                (HTML, Body::from_stream(failed))
            }),
        );
    assert_eq!(sorta_next::fetch_html(&router, "/template", StatusCode::OK).await.unwrap(), "<h1>Slow down</h1>");
    for (path, reason) in [
        ("/status", "expected 200 OK, got 404 Not Found"),
        ("/redirect", "expected 200 OK, got 307 Temporary Redirect"),
        ("/not-html", "expected Content-Type text/html"),
        ("/empty", "empty HTML body"),
        ("/encoded", "expected identity encoding"),
        ("/broken", "could not read the HTML body"),
    ] {
        let error = sorta_next::fetch_html(&router, path, StatusCode::OK).await.unwrap_err();
        assert_eq!(error, format!("{path}: {reason}"));
    }
}
