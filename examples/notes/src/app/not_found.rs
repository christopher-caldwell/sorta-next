use axum::http::StatusCode;
use pages::prelude::*;

pub async fn page() -> Page {
    Page::new("Not found", rsx! { <h1 class="text-2xl text-ink">"Page not found"</h1> })
        .noindex()
        .status(StatusCode::NOT_FOUND)
}
