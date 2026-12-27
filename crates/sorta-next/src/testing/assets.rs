use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};

use crate::{assets::Asset, fetch_request};

/// Check one complete build asset table through the assembled router.
///
/// Each GET requests identity encoding and requires 200, the declared content type, and
/// the exact embedded bytes. Failures are listed by path without including response bodies.
/// Pass only offline fixtures since fallback handlers can run. Requires the `testing` feature.
pub async fn check_assets(router: &Router, assets: &[Asset]) -> Result<(), String> {
    let mut errors = Vec::new();
    for asset in assets {
        if let Err(reason) = check_asset(router, asset).await {
            errors.push((asset.path, reason));
        }
    }
    if errors.is_empty() {
        return Ok(());
    }
    errors.sort_unstable();
    Err(errors.into_iter().map(|(path, reason)| format!("{path}: {reason}")).collect::<Vec<_>>().join("\n"))
}

async fn check_asset(router: &Router, asset: &Asset) -> Result<(), String> {
    let request = Request::get(asset.path)
        .header(header::ACCEPT_ENCODING, "identity")
        .body(Body::empty())
        .map_err(|_| "invalid request path")?;
    let response = fetch_request(router, request).await;
    if response.status != StatusCode::OK {
        return Err(format!("expected 200 OK, got {}", response.status));
    }
    let mut content_types = response.headers.get_all(header::CONTENT_TYPE).iter();
    if !content_types.next().is_some_and(|value| value == asset.content_type) || content_types.next().is_some() {
        return Err(format!("expected Content-Type {}", asset.content_type));
    }
    for encoding in response.headers.get_all(header::CONTENT_ENCODING) {
        if !encoding
            .to_str()
            .is_ok_and(|value| value.split(',').all(|coding| coding.trim().eq_ignore_ascii_case("identity")))
        {
            return Err("expected identity encoding".into());
        }
    }
    if response.body.as_ref() != asset.identity {
        return Err("body differs from embedded bytes".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use axum::{http::HeaderMap, response::Redirect, routing::get};

    use super::*;
    use crate::{Page, assets};

    const SCRIPT: Asset = Asset {
        path: "/script.js",
        content_type: "text/javascript",
        identity: b"export {};",
        br: b"brotli copy",
        gzip: b"gzip copy",
        etag: "123",
    };
    const STYLE: Asset = Asset { path: "/style.css", content_type: "text/css", identity: b"body {}", ..SCRIPT };

    #[tokio::test]
    async fn checks_empty_table_and_two_assets() {
        check_assets(&Router::new(), &[]).await.unwrap();
        let router = assets::routes(&[SCRIPT]).route(
            STYLE.path,
            get(|headers: HeaderMap| async move {
                assert_eq!(headers[header::ACCEPT_ENCODING], "identity");
                ([(header::CONTENT_TYPE, STYLE.content_type), (header::CONTENT_ENCODING, "Identity")], STYLE.identity)
            }),
        );
        check_assets(&router, &[SCRIPT, STYLE]).await.unwrap();
    }

    #[tokio::test]
    async fn reports_omission_and_redirect_in_path_order() {
        let router = Router::new().route(STYLE.path, get(|| async { Redirect::temporary("/script.js") }));
        let error = check_assets(&router, &[STYLE, SCRIPT]).await.unwrap_err();
        assert_eq!(
            error,
            "/script.js: expected 200 OK, got 404 Not Found\n/style.css: expected 200 OK, got 307 Temporary Redirect"
        );
    }

    #[tokio::test]
    async fn reports_bare_html_fallback_and_wrong_mime_without_showing_bodies() {
        let router = Router::new()
            .route(STYLE.path, get(|| async { ([(header::CONTENT_TYPE, SCRIPT.content_type)], STYLE.identity) }))
            .fallback(|| async { Page::new("Fallback", hypertext::Raw::dangerously_create("<p>fallback body</p>")) });
        let error = check_assets(&router, &[SCRIPT, STYLE]).await.unwrap_err();
        assert_eq!(
            error,
            "/script.js: expected Content-Type text/javascript\n/style.css: expected Content-Type text/css"
        );
    }

    #[tokio::test]
    async fn rejects_one_wrong_byte_and_non_identity_encoding() {
        let router = Router::new()
            .route(SCRIPT.path, get(|| async { ([(header::CONTENT_TYPE, SCRIPT.content_type)], "export {x;") }))
            .route(
                STYLE.path,
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, STYLE.content_type), (header::CONTENT_ENCODING, "identity, gzip")],
                        STYLE.identity,
                    )
                }),
            );
        let error = check_assets(&router, &[STYLE, SCRIPT]).await.unwrap_err();
        assert_eq!(error, "/script.js: body differs from embedded bytes\n/style.css: expected identity encoding");
    }
}
