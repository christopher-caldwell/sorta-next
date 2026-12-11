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
    let too_many = sorta_next::fetch(&pages, "/too-many-requests").await;
    assert_eq!(too_many.status, StatusCode::TOO_MANY_REQUESTS, "the page answers its own status");
    pages.layer(from_fn_with_state(too_many.body, limit))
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
        let json = headers.get(header::ACCEPT).is_some_and(|accept| accept == "application/json");
        match json {
            true => (StatusCode::NOT_FOUND, [(header::CONTENT_TYPE, "application/json")], "{\"error\":\"not found\"}")
                .into_response(),
            false => (StatusCode::NOT_FOUND, "not found").into_response(),
        }
    });
    let plain = sorta_next::fetch(&router, "/x").await;
    assert_eq!(plain.text(), "not found");
    let request = Request::get("/x").header(header::ACCEPT, "application/json").body(Body::empty()).unwrap();
    let json = sorta_next::fetch_request(&router, request).await;
    assert_eq!((json.status, json.text().as_str()), (StatusCode::NOT_FOUND, "{\"error\":\"not found\"}"));
    assert_eq!(json.headers[header::CONTENT_TYPE], "application/json");
}
