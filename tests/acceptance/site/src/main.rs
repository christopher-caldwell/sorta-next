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
    app::router(&state)
        .merge(sorta_next::assets::routes(styles::ASSETS))
        .merge(sorta_next::assets::routes(scripts::ASSETS))
        .with_state(state)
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
    async fn home_renders_in_the_layout() {
        let page = sorta_next::testing::get(&super::router(), "/").await;
        assert_eq!(page.status, 200);
        assert!(page.text().contains("<title>Hello</title>"), "{}", page.text());
        assert!(page.text().contains(r#"<a href="/about">"#), "{}", page.text());
    }
}
