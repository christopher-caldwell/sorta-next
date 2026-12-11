//! The example site for everything server-side: state, a page that reads it, a dynamic
//! route that can answer 404, a form that re-shows itself with errors, a guarded page, a
//! JSON endpoint, and tests for each. `examples/calendar` is the example for a static site.

use std::sync::{
    Arc, Mutex,
    atomic::AtomicUsize,
};

use axum::{Json, extract::State, routing::get};
use serde::Serialize;

mod components;
mod guards;
#[cfg(test)]
mod tests;

mod app {
    include!(concat!(env!("OUT_DIR"), "/routes.rs"));
}

mod styles {
    include!(concat!(env!("OUT_DIR"), "/styles.rs"));
}

/// The client scripts in scripts/: `scripts::NOTE_FORM`, and `ASSETS` for serving them.
mod scripts {
    include!(concat!(env!("OUT_DIR"), "/scripts.rs"));
}

#[derive(Clone, Serialize)]
pub struct Note {
    pub id: u32,
    pub title: String,
    pub body: String,
    pub tag: Option<String>,
}

/// What every handler can reach through `State<AppState>`. A real site holds its database
/// pool and service clients here.
#[derive(Clone)]
pub struct AppState {
    pub notes: Arc<Mutex<Vec<Note>>>,
    /// Requests under /admin so far, counted by that folder's `middleware.rs`.
    pub admin_requests: Arc<AtomicUsize>,
}

/// A JSON endpoint: plain axum, added in `router()`.
async fn api_notes(State(state): State<AppState>) -> Json<Vec<Note>> {
    Json(state.notes.lock().unwrap().clone())
}

/// Every route, rendered: the generated pages plus everything else, with state applied and
/// rendered pages compressed. `export` renders from it.
fn site() -> axum::Router {
    let notes = vec![
        Note { id: 1, title: "First note".into(), body: "Hello there.".into(), tag: Some("intro".into()) },
        Note { id: 2, title: "Second note".into(), body: "Buy milk.".into(), tag: None },
    ];
    let state = AppState { notes: Arc::new(Mutex::new(notes)), admin_requests: Arc::default() };
    app::router(&state)
        .merge(sorta_next::assets::routes(styles::ASSETS))
        .merge(sorta_next::assets::routes(scripts::ASSETS))
        .route("/api/notes", get(api_notes))
        .with_state(state)
        .layer(sorta_next::compression())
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

/// The directory `notes export <dir>` wrote, when the server should answer the exported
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
                "usage: notes              serve on PORT, and from {EXPORT_DIR_VAR} if set\n       notes export <dir> write the .prerender() pages to <dir>"
            );
            std::process::exit(2);
        }
    }
}

async fn serve() {
    let port = std::env::var("PORT").unwrap_or_else(|_| "4020".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}")).await.unwrap();
    println!("notes: http://127.0.0.1:{port}");
    axum::serve(listener, router()).await.unwrap();
}

/// `notes export <dir>`: renders every page marked `.prerender()` into `<dir>`. Uses
/// [`site`], not [`router`], so it works with `SORTA_NEXT_EXPORT_DIR` already set to `<dir>`
/// before the first export (as in a Dockerfile).
async fn export(dir: &str) {
    match sorta_next::export::export(site(), app::FIXED_PATHS, std::path::Path::new(dir)).await {
        Ok(report) => print!("{report}"),
        Err(error) => {
            eprintln!("notes export: {error}");
            std::process::exit(1);
        }
    }
}
