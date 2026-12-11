//! The validator: a weak `ETag` of a finished 200 response, and a 304 for a request that
//! already has it. `app::router()` applies it to everything the files under `src/app`
//! answer (through `__private::app`); [`validators()`] is the same rule as a layer for any
//! other routes a site adds.
//!
//! A response whose own `cache-control` says `no-store` gets neither: nothing may keep it, so
//! there is nothing to revalidate.

use std::{convert::Infallible, hash::Hasher as _};

use axum::{
    body::{Body, HttpBody as _, to_bytes},
    extract::Request,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
};
use tower::{Layer, Service, util::BoxCloneSyncService};

use crate::{__private::InApp, Meta};

/// The largest body that is hashed. A response with a known length above it, and one with no
/// known length (a stream), is passed through untouched: validating means holding the whole
/// body in memory once.
const MAX_BODY: usize = 4 * 1024 * 1024;

/// A layer that gives a response a weak `ETag` and answers a matching `If-None-Match` with
/// `304 Not Modified`. `app::router()` already does this for every route under `src/app`;
/// this is for the routes a site adds itself (a `robots.txt`, a sitemap, a `security.txt`,
/// a text route), which are plain axum routes:
///
/// ```ignore
/// let router = app::router()
///     .route("/robots.txt", get(robots))
///     .route("/sitemap.xml", get(sitemap))
///     .with_state(state)
///     .layer(sorta_next::validators());
/// ```
///
/// The rules are the pages' own:
///
/// - Only a `200` answer to a GET or HEAD. Redirects, errors and other methods pass through.
/// - Only a body of known length, up to 4 MiB. A stream is left alone.
/// - A response that already has an `ETag` (a file server's, a page's own) keeps it.
/// - A response whose `cache-control` has `no-store` gets none, and is never answered 304.
///
/// The tag is weak (`W/"..."`) and is of the finished bytes, so put this layer inside
/// [`compression()`](crate::compression), which changes them. It does not make
/// [`Page`](crate::Page)s of a route outside `src/app` find their layouts.
pub fn validators() -> Validators {
    Validators
}

/// The layer [`validators()`] returns.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Validators;

impl<S> Layer<S> for Validators
where
    S: Service<Request, Error = Infallible> + Clone + Send + Sync + 'static,
    S::Response: IntoResponse + 'static,
    S::Future: Send + 'static,
{
    type Service = BoxCloneSyncService<Request, Response, Infallible>;

    fn layer(&self, inner: S) -> Self::Service {
        BoxCloneSyncService::new(from_fn(|request: Request, next: Next| validate(false, request, next)).layer(inner))
    }
}

/// What `app::router()` puts outside every layout: [`validate`], and the mark that a page
/// went through the generated router.
pub(crate) async fn app(request: Request, next: Next) -> Response {
    validate(true, request, next).await
}

/// Gives a 200 GET or HEAD response with no `ETag` of its own a weak one, answering a
/// matching `If-None-Match` with 304. `mark` also marks a [`Meta`] response as having come
/// through the app.
async fn validate(mark: bool, request: Request, next: Next) -> Response {
    let reading = matches!(*request.method(), Method::GET | Method::HEAD);
    let conditional = reading.then(|| request.headers().get(header::IF_NONE_MATCH).cloned()).flatten();
    let mut response = next.run(request).await;
    if mark && response.extensions().get::<Meta>().is_some() {
        response.extensions_mut().insert(InApp);
    }
    if !reading
        || response.status() != StatusCode::OK
        || response.headers().contains_key(header::ETAG)
        || no_store(response.headers())
        || !response.body().size_hint().exact().is_some_and(|length| length <= MAX_BODY as u64)
    {
        return response;
    }
    // The one place the finished response is buffered. A page's body is already one buffer
    // (each layout replaced it), so this takes it without copying it.
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_BODY).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let tag = tag_of(&bytes);
    if conditional.is_some_and(|sent| matches(&sent, &tag)) {
        parts.status = StatusCode::NOT_MODIFIED;
        strip_representation(&mut parts.headers);
        parts.headers.insert(header::ETAG, tag);
        return Response::from_parts(parts, Body::empty());
    }
    parts.headers.insert(header::ETAG, tag);
    parts.headers.insert(header::CONTENT_LENGTH, HeaderValue::from(bytes.len()));
    Response::from_parts(parts, Body::from(bytes))
}

/// `W/"<16 hex digits>"`: a weak tag, since the same page goes out under more than one
/// encoding. The hash is std's SipHash with fixed keys, so the same HTML gets the same tag
/// in every process of one build.
pub(crate) fn tag_of(html: &[u8]) -> HeaderValue {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hasher.write(html);
    HeaderValue::from_str(&format!("W/\"{:016x}\"", hasher.finish())).expect("hex is a valid header value")
}

/// Weak comparison (RFC 9110, 13.1.2): `W/` is ignored on both sides, and `*` matches.
fn matches(sent: &HeaderValue, tag: &HeaderValue) -> bool {
    let Ok(sent) = sent.to_str() else { return false };
    let opaque = |tag: &str| tag.trim().trim_start_matches("W/").to_owned();
    let ours = opaque(tag.to_str().expect("the tag is ASCII"));
    sent.trim() == "*" || sent.split(',').any(|sent| opaque(sent) == ours)
}

/// Whether any `cache-control` header has the `no-store` directive (names are
/// case-insensitive, RFC 9111 5.2).
fn no_store(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::CACHE_CONTROL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|directive| directive.trim().eq_ignore_ascii_case("no-store"))
}

/// What a 304 does not carry: the headers that describe a body (RFC 9110, 15.4.5). The rest,
/// such as `cache-control` and `vary`, stay.
fn strip_representation(headers: &mut HeaderMap) {
    for name in [header::CONTENT_LENGTH, header::CONTENT_TYPE, header::CONTENT_ENCODING, header::TRANSFER_ENCODING] {
        headers.remove(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparison_is_weak_and_lists_and_stars_match() {
        let tag = tag_of(b"<p>A</p>");
        let raw = tag.to_str().unwrap().to_owned();
        let strong = raw.trim_start_matches("W/").to_owned();
        for sent in [raw.clone(), strong, format!("\"x\", {raw}"), "*".to_owned()] {
            assert!(matches(&HeaderValue::from_str(&sent).unwrap(), &tag), "{sent}");
        }
        assert!(!matches(&HeaderValue::from_static("W/\"0000000000000000\""), &tag));
        assert_eq!(tag_of(b"<p>A</p>"), tag, "the same HTML, the same tag");
        assert_ne!(tag_of(b"<p>B</p>"), tag);
    }

    #[test]
    fn no_store_is_found_in_any_cache_control_header() {
        let with = |values: &[&str]| {
            let mut headers = HeaderMap::new();
            for value in values {
                headers.append(header::CACHE_CONTROL, HeaderValue::from_str(value).unwrap());
            }
            no_store(&headers)
        };
        assert!(with(&["private, no-store"]));
        assert!(with(&["No-Store"]));
        assert!(with(&["private", "no-store"]));
        assert!(!with(&["private, no-cache"]));
        assert!(!with(&["no-storey"]));
        assert!(!with(&[]));
    }
}
