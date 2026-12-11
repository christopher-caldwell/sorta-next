//! The validator every rendered page gets: a weak `ETag` of the finished HTML, and a 304
//! for a request that already has it. Applied once, outside every layout, by the generated
//! `app::router()` (through `__private::app`).
//!
//! A page whose own `cache-control` says `no-store` gets neither: nothing may keep it, so
//! there is nothing to revalidate.

use std::hash::Hasher as _;

use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{__private::InApp, Meta};

/// Marks a page response as having come through the app, and gives a 200 page with no
/// `ETag` of its own a weak one, answering a matching GET or HEAD with 304. Responses that
/// are not pages pass through as they are.
pub(crate) async fn page(request: Request, next: Next) -> Response {
    let conditional = matches!(*request.method(), Method::GET | Method::HEAD)
        .then(|| request.headers().get(header::IF_NONE_MATCH).cloned())
        .flatten();
    let mut response = next.run(request).await;
    if response.extensions().get::<Meta>().is_none() {
        return response;
    }
    response.extensions_mut().insert(InApp);
    if response.status() != StatusCode::OK
        || response.headers().contains_key(header::ETAG)
        || no_store(response.headers())
    {
        return response;
    }
    // The one place the finished page is buffered: each layout has already replaced the body
    // with a single buffer of HTML, so this takes that buffer without copying it.
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, usize::MAX).await else {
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
