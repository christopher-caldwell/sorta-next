//! A response from the router in-process, as bytes: for a page needed outside a request.

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{Extensions, HeaderMap, Request, StatusCode},
};
use tower::ServiceExt as _;

/// What [`fetch`] got back.
#[derive(Debug)]
pub struct Fetched {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// The response's extensions, such as [`Meta`](crate::Meta) on a page.
    pub extensions: Extensions,
    pub body: Bytes,
}

/// GETs `path` from `router` in-process, through every layer and layout it has, and returns
/// the whole response with its body read. No port, no server, no network.
///
/// For a page a site needs as bytes outside a request, built once at startup: the page a
/// rate limiter answers with, or the 404 a static-file fallback serves.
///
/// ```ignore
/// let too_many = sorta_next::fetch(&app::router().with_state(state.clone()), "/too-many-requests").await;
/// assert_eq!(too_many.status, StatusCode::OK);
/// let html = too_many.body; // the whole document, layouts and all
/// ```
///
/// Panics if `path` is not a valid URI (it is a constant in the code), or if the body cannot
/// be read (a page's never fails).
pub async fn fetch(router: &Router, path: &str) -> Fetched {
    let request = Request::get(path)
        .body(Body::empty())
        .unwrap_or_else(|_| panic!("sorta_next::fetch: {path:?} is not a valid URI"));
    send(router, request).await
}

/// [`fetch`] for any request: `sorta_next::testing` and `sorta_next::export` send theirs through it.
pub(crate) async fn send(router: &Router, request: Request<Body>) -> Fetched {
    let response = router.clone().oneshot(request).await.expect("an axum router is infallible");
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.expect("sorta_next::fetch: the response body could not be read");
    Fetched { status: parts.status, headers: parts.headers, extensions: parts.extensions, body }
}
