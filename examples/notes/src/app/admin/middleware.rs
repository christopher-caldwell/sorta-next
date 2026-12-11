//! Wraps every route under /admin: the page, its other methods, and any page added below.
//! For what is not a guard: a guard (an extractor, `crate::guards::Admin`) decides who may
//! see a page; this sets what every answer in the folder carries.

use axum::{
    Router,
    extract::Request,
    http::{HeaderValue, header},
    middleware::{Next, from_fn},
    response::Response,
};

use crate::AppState;

pub fn middleware(router: Router<AppState>) -> Router<AppState> {
    router.route_layer(from_fn(private))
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
