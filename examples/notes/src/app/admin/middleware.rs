//! Wraps every route under /admin: the page, its other methods, and any page added below.
//! For what is not a guard: a guard (an extractor, `crate::guards::Admin`) decides who may
//! see a page; this sets what every answer in the folder carries.

use std::sync::atomic::Ordering;

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, header},
    middleware::{Next, from_fn, from_fn_with_state},
    response::Response,
};

use crate::AppState;

/// `state` is for a layer that needs it: `count` takes it with `from_fn_with_state`. A layer
/// that does not, like `private`, uses `from_fn`.
pub fn middleware(router: Router<AppState>, state: &AppState) -> Router<AppState> {
    router.route_layer(from_fn(private)).route_layer(from_fn_with_state(state.clone(), count))
}

/// Admin answers depend on who asks: no cache keeps them (so no `ETag` either), and no
/// search engine lists them.
async fn private(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    headers.insert("x-robots-tag", HeaderValue::from_static("noindex"));
    response
}

/// Numbers every request under /admin, in the state every handler shares.
async fn count(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let number = state.admin_requests.fetch_add(1, Ordering::Relaxed) + 1;
    let mut response = next.run(request).await;
    response.headers_mut().insert("x-admin-request", HeaderValue::from(number));
    response
}
