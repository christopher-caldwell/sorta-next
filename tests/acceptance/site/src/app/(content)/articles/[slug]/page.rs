use axum::{extract::Path, http::StatusCode};
use sorta_next::prelude::*;

pub async fn page(Path(slug): Path<String>) -> Page {
    match slug.as_str() {
        "café &? #%2F" => Page::new("Article", rsx! { <p>(slug.as_str())</p> }).prerender(),
        "runtime" => Page::new("Dynamic", rsx! { <p>"Rendered on request"</p> }),
        _ => Page::new("Missing", "").status(StatusCode::NOT_FOUND),
    }
}
