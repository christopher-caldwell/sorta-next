use std::io::Read;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};

use super::{get, send};
use crate::{
    Fetched,
    exported::{ExportReadFailed, Exported},
};

/// Check a site's promised exports through its assembled router, including middleware.
/// For each path, require a 200 from an exported file and compare Brotli and gzip
/// responses to the original. A missing optional encoding may return the original.
/// With a separate rendering router, also compare its uncompressed body and content type.
///
/// Pass only repeatable, offline fixtures. These GETs may reach fallback handlers.
/// Requires both the `testing` and `export` features.
pub async fn check_exports(served: &Router, paths: &[&str], rendered: Option<&Router>) -> Result<(), String> {
    let mut errors = Vec::new();
    for &path in paths {
        if let Err(error) = check_path(served, path, rendered).await {
            errors.push(format!("{path}: {error}"));
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

async fn check_path(served: &Router, path: &str, rendered: Option<&Router>) -> Result<(), String> {
    let original = exported_get(served, path, "identity").await?;
    if original.headers.contains_key(header::CONTENT_ENCODING) {
        return Err("expected an uncompressed original".into());
    }
    let content_type = original.headers.get(header::CONTENT_TYPE);
    if content_type.is_some_and(|v| v.as_bytes().starts_with(b"text/html")) && original.body.trim_ascii().is_empty() {
        return Err("empty HTML".into());
    }
    if let Some(router) = rendered {
        let page = get(router, path).await;
        if page.extensions.get::<Exported>().is_some() || page.extensions.get::<ExportReadFailed>().is_some() {
            return Err("comparison router must render without an export".into());
        }
        if page.status != StatusCode::OK {
            return Err(format!("rendering returned {}", page.status));
        }
        if page.headers.get(header::CONTENT_TYPE) != content_type || page.body != original.body {
            return Err("rendered body or content type differs from the export".into());
        }
    }

    for coding in ["br", "gzip"] {
        let copy = exported_get(served, path, coding).await?;
        if copy.headers.get(header::CONTENT_TYPE) != content_type {
            return Err(format!("{coding}: content type differs from the original"));
        }
        let Some(encoding) = copy.headers.get(header::CONTENT_ENCODING) else {
            if copy.body != original.body {
                return Err(format!("{coding}: identity fallback differs from the original"));
            }
            continue;
        };
        if encoding != coding {
            return Err(format!("{coding}: unexpected content encoding {encoding:?}"));
        }
        let reader: Box<dyn Read + '_> = match coding {
            "br" => Box::new(brotli::Decompressor::new(copy.body.as_ref(), 4096)),
            _ => Box::new(flate2::read::MultiGzDecoder::new(copy.body.as_ref())),
        };
        // A single extra byte proves a mismatch, even if a damaged copy expands much further.
        let mut decoded = Vec::new();
        reader
            .take(original.body.len() as u64 + 1)
            .read_to_end(&mut decoded)
            .map_err(|error| format!("{coding}: {error}"))?;
        if decoded != original.body {
            return Err(format!("{coding}: decoded body differs from the original"));
        }
    }
    Ok(())
}

async fn exported_get(router: &Router, path: &str, coding: &str) -> Result<Fetched, String> {
    let request = Request::get(path)
        .header(header::ACCEPT_ENCODING, coding)
        .body(Body::empty())
        .map_err(|error| error.to_string())?;
    let answer = send(router, request).await;
    if answer.extensions.get::<ExportReadFailed>().is_some() {
        return Err(format!("{coding}: export read failed, fallback answered {}", answer.status));
    }
    if answer.status != StatusCode::OK || answer.extensions.get::<Exported>().is_none() {
        return Err(format!(
            "{coding}: expected an exported 200, got {} {}",
            answer.status,
            if answer.extensions.get::<Exported>().is_some() { "from export" } else { "without export marker" }
        ));
    }
    Ok(answer)
}
