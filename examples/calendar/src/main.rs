//! Yours, not generated. The pages are one `Router`; everything else is ordinary axum.

use axum::{http::header, routing::get};
use tower_http::services::{ServeDir, ServeFile};

mod components;
mod constants;
mod sitemap;
#[cfg(test)]
mod tests;

mod app {
    include!(concat!(env!("OUT_DIR"), "/routes.rs"));
}

/// The stylesheet compiled from styles/app.css by build.rs: `CSS`, its URL `HREF`, and
/// `ASSETS` for serving it.
mod styles {
    include!(concat!(env!("OUT_DIR"), "/styles.rs"));
}

/// The client scripts in scripts/, embedded by build.rs: one URL constant per file
/// (`scripts::BOOKING`), and `ASSETS` for serving them.
mod scripts {
    include!(concat!(env!("OUT_DIR"), "/scripts.rs"));
}

#[derive(Clone)]
pub struct AppState {}

async fn robots() -> ([(header::HeaderName, &'static str); 1], String) {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        format!("User-agent: *\nDisallow: /api/\n\nSitemap: {}/sitemap.xml\n", constants::SITE_ORIGIN),
    )
}

/// Every route, rendered: the generated pages plus everything else, with state applied and
/// rendered pages compressed. `export` renders from it.
fn site() -> axum::Router {
    let static_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/static");
    let state = AppState {};
    let mut router = app::router(&state)
        .merge(sorta_next::assets::routes(styles::ASSETS))
        .merge(sorta_next::assets::routes(scripts::ASSETS))
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap::sitemap))
        // Files in examples/calendar/static are served under /assets.
        .nest_service("/assets", ServeDir::new(static_dir));
    for file in ["favicon-32.png", "favicon-192.png", "apple-touch-icon.png", "favicon.ico", "og-image.png"] {
        router = router.route_service(&format!("/{file}"), ServeFile::new(format!("{static_dir}/{file}")));
    }
    // The routes added above are not pages: `validators()` gives them the weak ETag and 304 the
    // pages get. Outside it, compression.
    router.with_state(state).layer(sorta_next::validators()).layer(sorta_next::compression())
}

/// What `main` serves and the tests call: [`site`], plus the exported pages answered from
/// files when `SORTA_NEXT_EXPORT_DIR` is set. Panics at startup if it names a directory that
/// does not exist or that no export wrote.
fn router() -> axum::Router {
    match std::env::var_os(EXPORT_DIR_VAR) {
        Some(dir) => sorta_next::exported::serve(site(), dir),
        None => site(),
    }
}

/// The directory `calendar export <dir>` wrote, when the server should answer the exported
/// pages from it. Unset in development and tests: every page is rendered per request.
const EXPORT_DIR_VAR: &str = "SORTA_NEXT_EXPORT_DIR";

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => serve().await,
        ["export", dir] => export(dir).await,
        _ => {
            eprintln!(
                "usage: calendar              serve on PORT, and from {EXPORT_DIR_VAR} if set\n       calendar export <dir> write the .prerender() pages to <dir>"
            );
            std::process::exit(2);
        }
    }
}

async fn serve() {
    let port = std::env::var("PORT").unwrap_or_else(|_| "4010".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await.unwrap();
    println!("calendar: http://127.0.0.1:{port}");
    axum::serve(listener, router()).await.unwrap();
}

/// What `calendar export` writes: every page marked `.prerender()`, and the two text routes,
/// so they are answered from files too.
fn export_routes() -> sorta_next::export::Routes {
    sorta_next::export::Routes::new(app::FIXED_PATHS).file("/robots.txt").file("/sitemap.xml")
}

/// `calendar export <dir>`: renders [`export_routes`] into `<dir>`. Uses
/// [`site`], not [`router`], so it works with `SORTA_NEXT_EXPORT_DIR` already set to `<dir>`
/// before the first export (as in a Dockerfile).
async fn export(dir: &str) {
    match sorta_next::export::export(site(), export_routes(), std::path::Path::new(dir)).await {
        Ok(report) => print!("{report}"),
        Err(error) => {
            eprintln!("calendar export: {error}");
            std::process::exit(1);
        }
    }
}
