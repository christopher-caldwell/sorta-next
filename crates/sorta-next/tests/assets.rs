//! `sorta_next::assets`: serving what `sorta_next_build` embedded and precompressed.

use std::io::Write as _;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use sorta_next::assets::{self, Asset};
use tower::ServiceExt as _;

const CSS: &str = "body { color: red } /* long enough to compress: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa */";

fn leak(bytes: Vec<u8>) -> &'static [u8] {
    Box::leak(bytes.into_boxed_slice())
}

/// What `sorta_next_build` generates for a stylesheet, built at test time.
fn stylesheet() -> &'static [Asset] {
    let mut br = brotli::CompressorWriter::new(Vec::new(), 4096, 11, 22);
    br.write_all(CSS.as_bytes()).unwrap();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    gz.write_all(CSS.as_bytes()).unwrap();
    Box::leak(Box::new([Asset {
        path: "/styles.0123456789.css",
        content_type: "text/css; charset=utf-8",
        identity: CSS.as_bytes(),
        br: leak(br.into_inner()),
        gzip: leak(gz.finish().unwrap()),
        etag: "0123456789abcdef",
    }]))
}

async fn send(router: &Router, method: Method, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut request = Request::builder().method(method).uri("/styles.0123456789.css");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = router.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
    let (parts, body) = response.into_parts();
    (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap().to_vec())
}

#[tokio::test]
async fn serves_the_best_accepted_encoding_with_immutable_caching() {
    let assets = stylesheet();
    let router: Router = assets::routes(assets);
    for (accept, encoding, body, tag) in [
        ("br, gzip", Some("br"), assets[0].br, "br"),
        ("gzip", Some("gzip"), assets[0].gzip, "gz"),
        ("br;q=0, gzip", Some("gzip"), assets[0].gzip, "gz"),
        ("identity", None, assets[0].identity, "id"),
    ] {
        let (status, headers, bytes) = send(&router, Method::GET, &[("accept-encoding", accept)]).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers.get(header::CONTENT_ENCODING).map(|v| v.to_str().unwrap()), encoding, "{accept}");
        assert_eq!(bytes, body, "{accept}");
        assert_eq!(headers[header::CONTENT_TYPE], "text/css; charset=utf-8");
        assert_eq!(headers[header::CONTENT_LENGTH], body.len().to_string());
        assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
        assert_eq!(headers[header::VARY], "accept-encoding");
        assert_eq!(headers[header::ETAG], format!("\"0123456789abcdef-{tag}\""));
    }
}

#[tokio::test]
async fn matching_etag_is_304_and_head_has_no_body() {
    let router: Router = assets::routes(stylesheet());
    let (status, headers, body) =
        send(&router, Method::GET, &[("accept-encoding", "br"), ("if-none-match", "\"0123456789abcdef-br\"")]).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_eq!(headers[header::CACHE_CONTROL], "public, max-age=31536000, immutable");
    let (status, ..) =
        send(&router, Method::GET, &[("accept-encoding", "gzip"), ("if-none-match", "\"0123456789abcdef-br\"")]).await;
    assert_eq!(status, StatusCode::OK, "the brotli tag does not match the gzip copy");

    let (status, headers, body) = send(&router, Method::HEAD, &[("accept-encoding", "br")]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    assert_eq!(headers[header::CONTENT_ENCODING], "br");
}

#[tokio::test]
async fn the_compression_layer_leaves_assets_alone() {
    let assets = stylesheet();
    let router: Router = assets::routes(assets).layer(sorta_next::compression());
    let (_, headers, body) = send(&router, Method::GET, &[("accept-encoding", "br, gzip")]).await;
    assert_eq!(headers[header::CONTENT_ENCODING], "br");
    assert_eq!(body, assets[0].br);
    let (_, headers, body) = send(&router, Method::GET, &[]).await;
    assert!(headers.get(header::CONTENT_ENCODING).is_none());
    assert_eq!(body, assets[0].identity);
}
