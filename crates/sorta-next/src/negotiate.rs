//! Choosing a stored encoding and answering conditional requests: shared by exported pages
//! and embedded assets.

use axum::http::{HeaderMap, HeaderValue, header};

/// Whether an `Accept-Encoding` value allows `coding`. A coding listed with `q=0` is refused;
/// one not listed is allowed if `*` is (with q above 0), and `identity` is allowed unless
/// refused.
pub(crate) fn accepts(accept_encoding: &str, coding: &str) -> bool {
    let mut star = None;
    for item in accept_encoding.split(',') {
        let mut parts = item.split(';');
        let name = parts.next().unwrap_or("").trim();
        let quality = parts
            .filter_map(|param| {
                let (key, value) = param.split_once('=')?;
                key.trim().eq_ignore_ascii_case("q").then(|| value.trim().parse::<f32>().unwrap_or(0.0))
            })
            .next()
            .unwrap_or(1.0);
        if name.eq_ignore_ascii_case(coding) {
            return quality > 0.0;
        }
        if name == "*" {
            star = Some(quality > 0.0);
        }
    }
    star.unwrap_or(coding == "identity")
}

/// Whether an `If-None-Match` value matches `etag` (weak comparison, as RFC 9110 says for
/// this header).
pub(crate) fn none_match(tags: &str, etag: &HeaderValue) -> bool {
    fn opaque(tag: &str) -> &str {
        tag.strip_prefix("W/").unwrap_or(tag)
    }
    let Ok(etag) = etag.to_str() else { return false };
    tags.trim() == "*" || tags.split(',').any(|tag| opaque(tag.trim()) == opaque(etag))
}

/// The `Accept-Encoding` value of a request, or `""`.
pub(crate) fn accept_encoding(headers: &HeaderMap) -> &str {
    headers.get(header::ACCEPT_ENCODING).and_then(|value| value.to_str().ok()).unwrap_or("")
}

/// Whether the response has no non-identity content encoding.
pub(crate) fn identity_encoding(headers: &HeaderMap) -> bool {
    headers.get_all(header::CONTENT_ENCODING).iter().all(|value| {
        value.to_str().is_ok_and(|value| value.split(',').all(|coding| coding.trim().eq_ignore_ascii_case("identity")))
    })
}

/// Whether the request's `If-None-Match` matches `etag`.
pub(crate) fn if_none_match(headers: &HeaderMap, etag: &HeaderValue) -> bool {
    headers.get(header::IF_NONE_MATCH).and_then(|value| value.to_str().ok()).is_some_and(|tags| none_match(tags, etag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_encoding_rules() {
        assert!(accepts("br, gzip", "br"));
        assert!(accepts("gzip;q=0.5, br;q=0.1", "br"));
        assert!(!accepts("br;q=0, gzip", "br"));
        assert!(!accepts("br;q=0.0", "br"));
        assert!(accepts("*", "br"));
        assert!(!accepts("*;q=0, gzip", "br"));
        assert!(accepts("*;q=0, gzip", "gzip"));
        assert!(!accepts("", "br"));
        assert!(accepts("", "identity"));
        assert!(!accepts("identity;q=0", "identity"));
        assert!(accepts("GZIP", "gzip"));
    }

    #[test]
    fn if_none_match_rules() {
        let etag = HeaderValue::from_static("\"1-2-br\"");
        assert!(none_match("\"1-2-br\"", &etag));
        assert!(none_match("\"x\", W/\"1-2-br\"", &etag));
        assert!(none_match("*", &etag));
        assert!(!none_match("\"1-2-gz\"", &etag));
    }
}
