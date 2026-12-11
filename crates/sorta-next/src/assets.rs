//! Serving the stylesheet and client scripts that `sorta_next_build` embedded and precompressed
//! at build time:
//!
//! ```ignore
//! app::router()
//!     .merge(sorta_next::assets::routes(styles::ASSETS))    // sorta_next_build::tailwind / stylesheet
//!     .merge(sorta_next::assets::routes(scripts::ASSETS))   // sorta_next_build::scripts
//! ```
//!
//! Every URL has a hash of the content in it, so the answer is cached forever:
//! `cache-control: public, max-age=31536000, immutable`, with brotli, gzip or the plain
//! bytes chosen by `Accept-Encoding`, a strong `ETag` per encoding, and `304` for a matching
//! `If-None-Match`. The [`compression`](crate::compression) layer leaves these responses
//! alone.

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

use crate::{Precompressed, negotiate};

/// One embedded file, as `sorta_next_build` generates it. Every field is `'static` data in the
/// binary.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Asset {
    /// The URL it is served at, with a content hash in it.
    pub path: &'static str,
    pub content_type: &'static str,
    pub identity: &'static [u8],
    /// Brotli, quality 11.
    pub br: &'static [u8],
    /// Gzip, level 9.
    pub gzip: &'static [u8],
    /// A hash of `identity`, without quotes; the ETag adds the encoding to it.
    pub etag: &'static str,
}

const IMMUTABLE: &str = "public, max-age=31536000, immutable";

impl Asset {
    /// The response to a GET with `headers`.
    pub fn respond(&self, headers: &HeaderMap) -> Response {
        let accept_encoding = negotiate::accept_encoding(headers);
        let (encoding, tag, body) = if negotiate::accepts(accept_encoding, "br") {
            (Some("br"), "br", self.br)
        } else if negotiate::accepts(accept_encoding, "gzip") {
            (Some("gzip"), "gz", self.gzip)
        } else {
            (None, "id", self.identity)
        };
        let etag = HeaderValue::from_str(&format!("\"{}-{tag}\"", self.etag)).expect("hex digits are a valid header");

        let mut response = if negotiate::if_none_match(headers, &etag) {
            StatusCode::NOT_MODIFIED.into_response()
        } else {
            let mut response = Response::new(Body::from(body));
            let headers = response.headers_mut();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(self.content_type));
            headers.insert(header::CONTENT_LENGTH, HeaderValue::from(body.len()));
            if let Some(encoding) = encoding {
                headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static(encoding));
            }
            response
        };
        let headers = response.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(IMMUTABLE));
        headers.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
        headers.insert(header::ETAG, etag);
        response.extensions_mut().insert(Precompressed);
        response
    }
}

/// A GET (and HEAD) route for each asset, at its `path`. Merge it into the site's router,
/// one line per generated module: `.merge(sorta_next::assets::routes(styles::ASSETS))`.
pub fn routes<S: Clone + Send + Sync + 'static>(assets: &'static [Asset]) -> Router<S> {
    assets.iter().fold(Router::new(), |router, asset| {
        router.route(asset.path, get(move |headers: HeaderMap| async move { asset.respond(&headers) }))
    })
}
