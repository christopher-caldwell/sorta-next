//! Yours, not generated. The pages are one `Router`; everything else is ordinary axum.

use tower_http::services::{ServeDir, ServeFile};

mod components;
mod constants;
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

/// Every route, rendered: the generated pages plus everything else, with state applied and
/// rendered pages compressed. `export` renders from it.
fn site() -> axum::Router {
    let static_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/static");
    let state = AppState {};
    let mut router = app::router(&state)
        .merge(sorta_next::assets::routes(styles::ASSETS))
        .merge(sorta_next::assets::routes(scripts::ASSETS))
        // Files in examples/calendar/static are served under /assets.
        .nest_service("/assets", ServeDir::new(static_dir));
    for file in ["favicon-32.png", "favicon-192.png", "apple-touch-icon.png", "favicon.ico", "og-image.png"] {
        router = router.route_service(&format!("/{file}"), ServeFile::new(format!("{static_dir}/{file}")));
    }
    // robots.txt, sitemap.xml and security.txt, from the site's facts: the sitemap lists the
    // fixed pages that are not `noindex` (so not `/manage`). Added around the whole router, so
    // a route of the site's own at one of those paths would win.
    let router = app::crawl(constants::SITE_ORIGIN)
        .disallow("/api/")
        .security(constants::BUSINESS.contact_email)
        .install(router.with_state(state));
    // The routes added above are not pages: `validators()` gives them the weak ETag and 304 the
    // pages get. Outside it, compression.
    router.layer(sorta_next::validators()).layer(sorta_next::compression())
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

/// `calendar export <dir>`: renders every page marked `.prerender()`, plus `robots.txt` and
/// `sitemap.xml` (`security.txt` reads the clock and stays rendered per request), into `<dir>`. Uses
/// [`site`], not [`router`], so it works with `SORTA_NEXT_EXPORT_DIR` already set to `<dir>`
/// before the first export (as in a Dockerfile).
async fn export(dir: &str) {
    match sorta_next::export::export(site(), app::FIXED_PATHS, std::path::Path::new(dir)).await {
        Ok(report) => print!("{report}"),
        Err(error) => {
            eprintln!("calendar export: {error}");
            std::process::exit(1);
        }
    }
}
