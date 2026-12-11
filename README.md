# sorta-next

A small Rust framework for server-rendered HTML sites on [axum](https://docs.rs/axum),
sort of like a very light Next.js: files under `src/app` become routes, `layout.rs` files
wrap them, and markup is written in `rsx!` with components whose props are checked at
compile time. Forms are plain HTTP handlers. Pages that are the same for everyone can be
exported to files at build time. The stylesheet and client scripts are hashed, embedded in
the binary and precompressed. One binary, no Node at runtime.

**What it is not:** not a client-side framework (no hydration, no components in the
browser, no client routing), not a bundler (scripts are plain `.js` modules; a site that
wants a bundler keeps its own), and not a database or auth layer: everything beyond
routing, layouts and markup is ordinary axum that the site writes.

The docs are written so an LLM can author a site and a person can review it:
[CONVENTIONS.md](CONVENTIONS.md) is the whole API and its patterns, and
[AGENTS.md](AGENTS.md) is the working loop.

## Status

Source: <https://github.com/christopher-caldwell/sorta-next>.

0.0.3. Used by ported sites. Every 0.0.x release may break the API (CHANGELOG lists each break, MIGRATING how to move up), and cargo treats each 0.0.x as incompatible with the last, so a site moves up by editing its version on purpose.
Rust 1.88 or later.

## Quick start

```toml
# Cargo.toml
[dependencies]
sorta-next = "0.0.3"
axum = "0.8"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }

[build-dependencies]
sorta-next-build = "0.0.3"
```

```rust
// build.rs
fn main() { sorta_next_build::generate(); }

// src/main.rs
mod app { include!(concat!(env!("OUT_DIR"), "/routes.rs")); }
#[derive(Clone)]
pub struct AppState;

#[tokio::main]
async fn main() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:4020").await.unwrap();
    let state = AppState;
    axum::serve(listener, app::router(&state).with_state(state)).await.unwrap();
}

// src/app/page.rs: the page at /
use sorta_next::prelude::*;

#[component]
fn greeting<'a>(name: &'a str, #[default("Hello")] word: &'a str) -> impl Renderable {
    rsx! { <h1>(word) ", " (name)</h1> }
}

pub async fn page() -> Page {
    Page::new("Hello", rsx! { <Greeting name="world" /> })
}
```

`cargo run`, then open <http://127.0.0.1:4020>. Add a `src/app/layout.rs` for the
document around every page, more folders with a `page.rs` for more URLs, and see
[CONVENTIONS.md](CONVENTIONS.md), "Starting a site", for styles, scripts, export and tests.
Before 0.0.3 is on crates.io, depend on a checkout by path (CONVENTIONS, "From a local
checkout").

## Examples

- [`examples/notes`](examples/notes): the server-side example. State, a form that
  re-shows itself with errors, a dynamic route that can answer 404, a guarded admin
  section with folder middleware, a JSON endpoint, a component with its own script, tests.
- [`examples/calendar`](examples/calendar): a styled content site (a port of a real
  booking site's pages). Groups, nested layouts, Tailwind, client scripts, static assets,
  every page exported at build time, with `robots.txt`, a sitemap and `security.txt` supplied by the framework.

Run one with `just setup` (once; fetches the Tailwind binary) and `cargo run -p notes`.

## Crates

| Crate | What |
|---|---|
| `sorta-next` | The runtime: `Page`, `Layout`, the prelude, assets, export, testing. |
| `sorta-next-build` | For `build.rs`: the router from `src/app`, the stylesheet, the scripts. |
| `sorta-next-macros` | `#[component]`. |
| `sorta-next-rsx` | `rsx!`: a fork of [hypertext](https://crates.io/crates/hypertext)'s macros. |

A site depends on the first two; the others come with them.

## Development

`just check` runs everything CI runs: formatting, clippy, tests, the no-`[patch]`
acceptance site, docs and packaging. [ROADMAP.md](ROADMAP.md) lists known gaps,
[CHANGELOG.md](CHANGELOG.md) the releases.

## Licence

MIT. `sorta-next-rsx` is derived from hypertext-macros, also MIT; its upstream licence is
in `crates/sorta-next-rsx/LICENSE-HYPERTEXT`.
