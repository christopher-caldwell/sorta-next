use sorta_next::prelude::*;

pub fn layout(_meta: &Meta, children: &str) -> Layout {
    Layout::new(rsx! { <section class="border-l-4 border-ink pl-4">(Raw::dangerously_create(children))</section> })
        .head(rsx! { <meta name="robots" content="noindex"> })
}

/// A `Meta` comes only from a page, so a layout is tested through the router.
#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request};

    #[tokio::test]
    async fn wraps_admin_pages_in_a_section() {
        let request = Request::get("/admin").header("cookie", "admin=1").body(Body::empty()).unwrap();
        let page = sorta_next::testing::send(&crate::router(), request).await;
        assert!(page.text().contains(r#"<section class="border-l-4 border-ink pl-4"><h1"#), "{}", page.text());
    }
}
