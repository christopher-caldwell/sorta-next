//! `sorta_next::compression()` as the one layer over a whole site: pages, and a `ServeDir` of
//! files in front of or beside them.

use std::io::Read as _;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    routing::get,
};
use tower::ServiceExt as _;
use tower_http::services::ServeDir;

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    std::io::Write::write_all(&mut flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast()), bytes)
        .unwrap();
    out
}

async fn get_with(
    router: &Router,
    path: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut request = Request::get(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = router.clone().oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
    let (parts, body) = response.into_parts();
    (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap().to_vec())
}

/// A folder served at the root with the pages as its fallback, compressed once, outermost.
fn site(dir: &std::path::Path) -> Router {
    let files = ServeDir::new(dir)
        .precompressed_gzip()
        .redirect_to_trailing_slash(false)
        .fallback(Router::new().route("/page", get(|| async { "p".repeat(2000) })).into_service());
    Router::new().fallback_service(files).layer(sorta_next::compression())
}

#[tokio::test]
async fn one_layer_over_a_serve_dir_compresses_text_and_leaves_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let text = "body { margin: 0 }\n".repeat(200);
    std::fs::write(dir.path().join("site.css"), &text).unwrap();
    std::fs::write(dir.path().join("clip.mp4"), vec![0u8; 4096]).unwrap();
    std::fs::write(dir.path().join("face.woff2"), vec![0u8; 4096]).unwrap();
    std::fs::write(dir.path().join("pre.txt"), "never read").unwrap();
    std::fs::write(dir.path().join("pre.txt.gz"), gz(&b"stored compressed ".repeat(100))).unwrap();
    let router = site(dir.path());
    let accept = [("accept-encoding", "br, gzip")];

    let (status, headers, body) = get_with(&router, "/site.css", &accept).await;
    assert_eq!((status, headers[header::CONTENT_ENCODING].to_str().unwrap()), (StatusCode::OK, "br"));
    assert!(body.len() < text.len() / 10);

    // Media and fonts: as they are.
    for file in ["/clip.mp4", "/face.woff2"] {
        let (_, headers, body) = get_with(&router, file, &accept).await;
        assert!(!headers.contains_key(header::CONTENT_ENCODING), "{file}");
        assert_eq!(body.len(), 4096, "{file}");
    }

    // A range of a compressible file: the bytes asked for, never compressed.
    let (status, headers, body) =
        get_with(&router, "/site.css", &[("accept-encoding", "br"), ("range", "bytes=0-9")]).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert!(!headers.contains_key(header::CONTENT_ENCODING));
    assert_eq!(&body[..], &text.as_bytes()[..10]);

    // A file the folder stores precompressed goes out as stored, once.
    let (_, headers, body) = get_with(&router, "/pre.txt", &[("accept-encoding", "gzip")]).await;
    assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
    let mut plain = String::new();
    flate2::read::GzDecoder::new(&body[..]).read_to_string(&mut plain).unwrap();
    assert_eq!(plain, "stored compressed ".repeat(100));

    // The pages behind the folder are compressed by the same layer.
    let (_, headers, _) = get_with(&router, "/page", &accept).await;
    assert_eq!(headers[header::CONTENT_ENCODING], "br");
}
