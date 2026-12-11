//! The recipe in CONVENTIONS, "A page as bytes at startup": pages that need the app's state
//! are rendered once after `with_state`, and the bytes go to the layer that sends them as
//! that layer's own state. Nothing is filled in later (no `OnceLock`, no second phase).

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
    routing::get,
};
use sorta_next::{Meta, Page, testing};

/// What the pages read. It holds no rendered page.
struct Site {
    name: &'static str,
}

type AppState = Arc<Site>;

fn layout(meta: &Meta, children: &str) -> String {
    format!("<html><title>{}</title><main>{children}</main></html>", meta.title)
}

/// Stands in for `app::router()`: a page at `/too-many-requests` that reads the state.
fn app_router() -> Router<AppState> {
    let too_many = |State(site): State<AppState>| async move {
        Page::new("Slow down", format!("<p>{} needs a minute.</p>", site.name))
            .status(StatusCode::TOO_MANY_REQUESTS)
            .header(header::CACHE_CONTROL, "no-store")
    };
    sorta_next::__private::app(sorta_next::with_layout(
        Router::new()
            .route("/", get(|| async { Page::new("Home", "<p>hi</p>") }))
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
