mod app {
    include!(concat!(env!("OUT_DIR"), "/routes.rs"));
}
mod styles {
    include!(concat!(env!("OUT_DIR"), "/styles.rs"));
}
mod scripts {
    include!(concat!(env!("OUT_DIR"), "/scripts.rs"));
}

/// What every handler can reach through `State<AppState>`.
#[derive(Clone)]
pub struct AppState;

fn router() -> axum::Router {
    let state = AppState;
    let router = app::router(&state)
        .merge(sorta_next::assets::routes(styles::ASSETS))
        .merge(sorta_next::assets::routes(scripts::ASSETS))
        .with_state(state);
    // robots.txt, sitemap.xml and security.txt: nothing written by hand.
    app::crawl("https://example.com")
        .disallow("/api/")
        .security("security@example.com")
        .install(router)
        .layer(sorta_next::validators())
        .layer(sorta_next::compression())
}

#[tokio::main]
async fn main() {
    let port = std::env::var("PORT").unwrap_or_else(|_| "4020".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await.unwrap();
    axum::serve(listener, router()).await.unwrap();
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn embedded_assets_are_served() {
        let router = super::router();
        sorta_next::testing::check_assets(&router, super::scripts::ASSETS).await.unwrap();
        sorta_next::testing::check_assets(&router, super::styles::ASSETS).await.unwrap();
    }

    #[tokio::test]
    async fn home_renders_in_the_layout() {
        let page = sorta_next::testing::get(&super::router(), "/").await;
        assert_eq!(page.status, 200);
        assert!(page.text().contains("<title>Hello</title>"), "{}", page.text());
        assert!(page.text().contains(r#"<a href="/about">"#), "{}", page.text());
    }

    #[tokio::test]
    async fn crawler_files_come_from_the_site_facts() {
        let router = super::router();
        let sitemap = sorta_next::testing::get(&router, "/sitemap.xml").await.text();
        assert!(sitemap.contains("<loc>https://example.com/about</loc>"), "{sitemap}");
        let robots = sorta_next::testing::get(&router, "/robots.txt").await.text();
        assert!(robots.contains("Sitemap: https://example.com/sitemap.xml"), "{robots}");
        let security = sorta_next::testing::get(&router, "/.well-known/security.txt").await.text();
        assert!(security.starts_with("Contact: mailto:security@example.com\nExpires: "), "{security}");
    }
}
