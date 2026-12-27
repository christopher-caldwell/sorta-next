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
    use super::app::routes::article;
    use sorta_next::{route_params::{Error, collect_paths}, testing::get};

    const RAW_SLUG: &str = "café &? #%2F";
    const ARTICLE: &str = "/articles/caf%C3%A9%20%26%3F%20%23%252F";

    #[tokio::test]
    async fn generated_route_takes_one_raw_segment() {
        let router = super::router();
        assert_eq!(article(RAW_SLUG).unwrap(), ARTICLE);
        let page = get(&router, ARTICLE).await;
        assert_eq!(page.status, 200);
        assert!(page.text().contains("<p>café &amp;? #%2F</p>"));
        assert_eq!(get(&router, &article("unknown").unwrap()).await.status, 404);
        assert_eq!(get(&router, "/articles/fixed").await.status, 200);
        assert_eq!(article("fixed"), Err(Error::FixedPath("/articles/fixed".into())));
        for segment in ["", ".", "..", "a/b", "a\\b"] {
            assert_eq!(article(segment), Err(Error::InvalidSegment(segment.into())));
        }
        assert_eq!(collect_paths([article("runtime"), article(RAW_SLUG)]).unwrap(), [ARTICLE, "/articles/runtime"]);
        assert_eq!(collect_paths([article("runtime"), article("runtime")]), Err(Error::DuplicatePath("/articles/runtime".into())));
    }

    #[cfg(feature = "export")]
    #[tokio::test]
    async fn generated_routes_export() {
        use sorta_next::{export, exported};

        let dir = std::path::PathBuf::from(std::env::var_os("ROUTE_ACCEPTANCE_EXPORT_DIR").unwrap());
        let paths = collect_paths([article("runtime"), article(RAW_SLUG), article("unknown")]).unwrap();
        let paths: Vec<_> = paths.iter().map(String::as_str).collect();
        let router = super::router();
        let report = export::export(router.clone(), export::Routes::new(&paths).require_paths([ARTICLE]), &dir).await.unwrap();
        assert!(report.skipped.iter().any(|entry| entry.path == "/articles/runtime"));
        let previous = std::fs::read(dir.join("articles/caf%C3%A9%20%26%3F%20%23%252F/index.html")).unwrap();
        let served = exported::serve(router.clone(), &dir);
        let response = get(&served, ARTICLE).await;
        assert!(response.extensions.get::<exported::Exported>().is_some());
        assert_eq!(response.body.as_ref(), previous);
        assert_eq!(get(&served, &article("unknown").unwrap()).await.status, 404);
        assert!(get(&served, "/articles/runtime").await.extensions.get::<exported::Exported>().is_none());

        for candidates in [[article("fixed"), article(RAW_SLUG)], [article(RAW_SLUG), article(RAW_SLUG)]] {
            assert!(collect_paths(candidates).is_err());
            let fresh = get(&served, ARTICLE).await;
            assert!(fresh.extensions.get::<exported::Exported>().is_some());
            assert_eq!(fresh.body.as_ref(), previous);
        }
    }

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
