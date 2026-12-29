# Conventions

A site is an ordinary axum server. Files under `src/app` become routes; everything else
(`main.rs`, state, forms, JSON endpoints, middleware, static files) is plain axum that you write.

The two example sites are the reference: `examples/notes` (state, a form, a guarded page, a 404
from a page, JSON, tests) and `examples/calendar` (a styled content site whose pages are all `.prerender()`ed). Copy
from them.

## Starting a site

Copy `examples/notes`, rename the package in `Cargo.toml` and replace the
`workspace = true` dependencies with the versions below. Edit `src/app/page.rs` and
run the site's tests. Leave pages dynamic until you need
[static export](#static-pages-and-compression).

```toml
# Cargo.toml
[dependencies]
axum = "0.8"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
serde = { version = "1", features = ["derive"] }
sorta-next = { version = "0.0.10", features = ["export"] }   # export: the `export` subcommand

[dev-dependencies]
sorta-next = { version = "0.0.10", features = ["testing"] }
insta = "1"
tempfile = "3"                    # for tests that export

[build-dependencies]
sorta-next-build = "0.0.10"
```

Nothing else: `rsx!` reaches its runtime through `sorta-next`, so a site never names
`hypertext` or `sorta-next-rsx`, and needs no `[patch]`. See "Adding sorta-next to a
project" for a local checkout and for an existing workspace.

```rust
// build.rs
fn main() {
    sorta_next_build::generate();                   // src/app -> the router
    sorta_next_build::tailwind("styles/app.css");   // or sorta_next_build::stylesheet(&[...]), see Styles
    sorta_next_build::scripts("scripts");           // client scripts, see Scripts
}
```

```rust
// src/main.rs
mod components;
#[cfg(test)]
mod tests;

mod app {
    include!(concat!(env!("OUT_DIR"), "/routes.rs")); // app::router(&state), app::not_found(), app::FIXED_PATHS
}
mod styles {
    include!(concat!(env!("OUT_DIR"), "/styles.rs")); // styles::HREF, styles::ASSETS
}
mod scripts {
    include!(concat!(env!("OUT_DIR"), "/scripts.rs")); // scripts::<NAME>, scripts::ASSETS
}

#[derive(Clone)]
pub struct AppState {} // must exist, even if empty

/// Every route, rendered. `export` renders from this.
fn site() -> axum::Router {
    let state = AppState {};
    app::router(&state) // the state goes to each folder's middleware.rs
        .merge(sorta_next::assets::routes(styles::ASSETS)) // see Styles
        .merge(sorta_next::assets::routes(scripts::ASSETS)) // see Scripts
        .with_state(state)
        .layer(sorta_next::compression()) // see Static pages and compression
}

/// What the server answers with, and what tests call: the site, plus exported pages from
/// files when SORTA_NEXT_EXPORT_DIR is set (it panics if that directory is missing or is not
/// an export).
fn router() -> axum::Router {
    match std::env::var_os("SORTA_NEXT_EXPORT_DIR") {
        Some(dir) => sorta_next::exported::serve(site(), dir),
        None => site(),
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => serve().await,
        ["export", dir] => export(dir).await,
        _ => {
            eprintln!("usage: <site> | <site> export <dir>");
            std::process::exit(2);
        }
    }
}

async fn serve() {
    let address = "127.0.0.1:4020";
    let listener = tokio::net::TcpListener::bind(address).await.unwrap();
    axum::serve(listener, router()).await.unwrap();
}

/// `<site> export <dir>`: writes the `.prerender()` pages to `<dir>`.
async fn export(dir: &str) {
    let dir = std::path::Path::new(dir);
    match sorta_next::export::export(site(), app::FIXED_PATHS, dir).await {
        Ok(report) => print!("{report}"),
        Err(error) => {
            eprintln!("export: {error}");
            std::process::exit(1);
        }
    }
}
```

The example sites' `main.rs` are this, plus their own routes. `export` renders from `site()`, not `router()`, so it runs even when `SORTA_NEXT_EXPORT_DIR` already
names the directory it is about to create (a Dockerfile that sets the variable first).

Plus `src/app/layout.rs`, `src/app/page.rs` and `src/app/not_found.rs`. Create `src/app`
before adding `build.rs`: without it the build stops with
``sorta-next-build: the crate `<site>` has no .../src/app folder``.

## Files

```
src/main.rs                 yours: state, extra routes, the listener
scripts/*.js                client scripts, embedded and hashed (see Scripts)
styles/app.css              the stylesheet (see Styles)
src/components.rs           components (or src/components/*.rs, declared like any module)
src/app/layout.rs           wraps every page
src/app/page.rs             GET /
src/app/not_found.rs        the 404 page
src/app/about/page.rs       GET /about
src/app/blog/[slug]/page.rs GET /blog/{slug}      ([...rest] catches the remaining path)
src/app/legal/layout.rs     wraps every page under /legal, inside the root layout
src/app/(policy)/layout.rs  a group: wraps the pages inside it, adds nothing to the URL
src/app/(policy)/privacy/page.rs   GET /privacy
src/app/admin/middleware.rs layers for every route under /admin (see Guards)
```

`build.rs` regenerates the router whenever `src/app` changes. Do not declare `page.rs`,
`layout.rs`, `middleware.rs` or `not_found.rs` as modules yourself, and do not import one from another:
their generated module names are private. Distinct paths such as `/foo-bar` and `/foo_bar` can coexist.
Code that two pages share goes in an ordinary module (`src/components.rs`, `src/forms.rs`), which they reach as `crate::...`. That includes
markup: a component used by two pages, or needed outside `src/app` (by a test, a JSON
endpoint rendering a fragment), belongs in `src/components`, since nothing outside a
`page.rs` can reach what is defined in it.

`app::FIXED_PATHS` is every page URL with no `[param]` or `[...rest]` segment, sorted:
`export` visits it, and the sitemap lists it (see Sitemaps).

Call `sorta_next_build::generate_with_routes()` in `build.rs` to also use fixed page URLs
as constants, for example `app::routes::CONTACT`. The root is `HOME`. Names use uppercase
ASCII letters and replace separators and punctuation with underscores. A digit-leading name
gets a leading underscore, and a lone underscore becomes `__`. Route groups add no segments.
If two fixed pages produce the same constant name, the opt-in build reports both files.
Import a constant under a local alias when the page needs a different name in site code.
Keep independent required-page checks, external URLs and query presets in the site.

To see the routes a site has, read the comment at the top of the generated file:
`head -20 target/debug/build/<site>-*/out/routes.rs`.

### Concrete paths for parameterized pages

To generate builders as well as fixed constants, use this in `build.rs`:

```rust
sorta_next_build::generate_with_route_builders(&[
    ("news", "/news/{slug}"), // src/app/(content)/news/[slug]/page.rs
]);
```

A declaration names a function and the discovered Axum pattern, without route groups.
`app::routes::news(raw_slug)` takes one raw `&str` and returns a `Result<String, route_params::Error>`.
It percent-encodes the UTF-8 bytes once, including any literal percent sign, and rejects
empty segments, slash, backslash, `.`, `..`, and URLs that would shadow an existing fixed page.
Families with several parameters or a catch-all continue to use their existing routes.

Use the same builder for links and for an app-supplied record iterator. For example,
`sorta_next::route_params::collect_paths(posts.iter().map(|post| app::routes::news(post.slug)))`
returns a sorted list or an error identifying the invalid or duplicate path. Validate before
calling export, then pass the fixed and concrete paths to `export::Routes::new`. A page still
needs `.prerender()` to be written. Choose the public records separately for `sitemap_extra`;
an export may include pages that should stay unlisted. The framework never enumerates records.

Every file starts with `use sorta_next::prelude::*;`.

## Pages

`page.rs` and `not_found.rs` export `pub async fn page`. It is an axum handler: take any
extractors, return a `Page`.

```rust
use axum::extract::{Path, State};
use sorta_next::prelude::*;

use crate::{AppState, components::PostCard};

pub async fn page(State(state): State<AppState>, Path(slug): Path<String>) -> Page {
    let post = state.db.post(&slug).await;

    Page::new(
        &post.title,                          // the <title>, passed to layouts as meta.title
        rsx_borrow! {
            <h1>(post.title)</h1>
            <PostCard post=(&post) />
        },
    )
    .description("Shown to layouts as meta.description")   // optional
    .head(rsx! { <script type="module" src=(crate::scripts::POST)></script> })   // optional
    .with(OgImage("/og/post.png"))                         // optional: typed data for layouts
    .noindex()                                             // optional, sets meta.noindex
    .status(axum::http::StatusCode::NOT_FOUND)             // optional
    .header("x-robots-tag", "noindex")                     // optional, repeatable: see below
    // .prerender()   only for a page that is the same for every request: see Static pages
}
```

A page returns only its own content. It never calls a layout.

### Headers and validators

`.header(name, value)` adds a response header, kept through the layouts; call it once per
header (a second call with the same name adds a second header). A handler never needs to
turn a `Page` into a `Response` to add one. The two a dynamic site needs:

```rust
// A page that reads the session (an account page, saved searches): no cache may keep it.
Page::new("Saved searches", body).header(header::CACHE_CONTROL, "private, no-store")

// A page that may be shown but not indexed (search results, a filtered listing).
Page::new("Results", body).header("x-robots-tag", "noindex, nofollow")
```

A name or value that is not valid in a header panics, like an invalid route: it is a
mistake in the code. Site-wide policy (security headers, `cache-control` for everything
else) is a tower layer in `main.rs`, not a call on every page.

**Every answer from `src/app` gets a validator.** `app::router(&state)` gives each GET or
HEAD answer with status 200 (a `Page`, JSON, a file a `page.rs` returns) a weak `ETag` of
the finished body (after every layout), and answers a GET or HEAD whose
`If-None-Match` matches with `304 Not Modified`, the `ETag` and no body (headers such as
`cache-control` are kept). It is done once, outside every layout, at the one place the
page is already a single buffer, so a site needs no validator middleware of its own and the
body is not buffered again. It costs what hashing the page costs (about 4 µs for 17 KB).

- Other statuses (a 404, a 422 form with errors), other methods (a POST answer), a response
  that sets its own `etag`, one whose size is not known up front (a stream) or is over 4 MiB
  are left alone.
- The tag is weak (`W/"..."`) because the same page goes out under more than one encoding.
  Exported pages (see Static pages) keep their own strong, per-encoding tags.
- A page whose own `cache-control` has `no-store` (`.header(header::CACHE_CONTROL,
  "private, no-store")`, or set by its folder's `middleware.rs`) gets no `ETag` and is never
  answered 304: nothing may keep it, so there is nothing to revalidate. That is the only
  opt-out. A `cache-control` added by a layer in `main.rs` is outside `app::router(&state)`
  and is not seen here.

**Routes you add yourself** (`.route`, `.nest_service`, `.merge`) are not under `src/app`, so
they get no validator from the router. To give them (or any router) the same weak `ETag`
and 304, add the layer, and put compression outside it:

```rust
router.with_state(state).layer(sorta_next::validators()).layer(sorta_next::compression())
```

`validators()` is the same code the generated router runs: it skips what already has an
`etag` or `no-store`, anything that is not a 200 GET or HEAD, streams, and bodies over
4 MiB. A response that passes through both gets one tag.

**Layouts wrap only what files under `src/app` return.** A `Page` returned from a route you
add yourself in `main.rs` reaches the browser as a bare fragment, with no `<html>`. Anything
that shows a page belongs in a `page.rs`.

### A page that may not exist, or may redirect

The return type is anything axum accepts. Responses that are not a `Page` (redirects, JSON,
files) pass through the layouts untouched.

```rust
// The site's own 404 page (src/app/not_found.rs), with its status:
pub async fn page(State(state): State<AppState>, Path(id): Path<u32>) -> Page {
    let Some(note) = state.find(id) else { return crate::app::not_found().await };
    Page::new(&note.title, rsx_borrow! { <h1>(note.title)</h1> })
}

// A page or a redirect:
pub async fn page(...) -> Result<Page, Redirect> {
    if moved { return Err(Redirect::permanent("/new-url")); }
    Ok(Page::new(...))
}
```

`crate::app::not_found()` is `not_found.rs`'s `page`; if that takes extractors, pass them.

**A route that can answer with the 404 page belongs in `src/app`, even if its normal answer
is a file.** Return `Response` and convert each answer:

```rust
// src/app/events/[file]/page.rs: GET /events/{file}, an .ics file or the site's 404 page.
use axum::{extract::Path, http::header, response::{IntoResponse, Response}};
use sorta_next::prelude::*;

pub async fn page(Path(file): Path<String>) -> Response {
    match crate::events::ics(&file) {
        Some(ics) => ([(header::CONTENT_TYPE, "text/calendar; charset=utf-8")], ics).into_response(),
        None => crate::app::not_found().await.into_response(),   // wrapped in the layouts
    }
}
```

The same handler as a `.route(...)` in `main.rs` would send the 404 as a bare fragment.
`sorta_next::testing::get`, `post_form` and `send` panic when that happens, naming the path, so
a test of the route catches it.

### Forms

A form is a plain HTML `<form method="post">`. To handle it at the page's own URL, export
`pub async fn post` at the top level of the same `page.rs` (also `put`, `patch`, `delete`). It is an axum handler like
`page`, and a `Page` it returns is wrapped in the layouts, so it can show the form again
with errors:

```rust
// src/app/new/page.rs
pub async fn page() -> Page {
    form_page(&NewNote::default(), None)
}

pub async fn post(State(state): State<AppState>, Form(form): Form<NewNote>) -> Result<Redirect, Page> {
    if form.title.trim().is_empty() {
        return Err(form_page(&form, Some("Title is required")).status(StatusCode::UNPROCESSABLE_ENTITY));
    }
    let id = state.add(form);
    Ok(Redirect::to(&format!("/notes/{id}")))   // 303, so a reload does not post again
}

fn form_page(form: &NewNote, error: Option<&str>) -> Page { ... }
```

A form that answers only with a redirect or JSON (to a result page, or to a script) can
instead be a plain route in `main.rs`: `.route("/api/contact", post(contact))`.

### Guards

To restrict pages, write an axum extractor whose rejection is the redirect, and take it as
a parameter. `examples/notes/src/guards.rs` is the example.

```rust
pub async fn page(_: Admin, State(state): State<AppState>) -> Page { ... }
```

A layout cannot guard its pages: it only sees finished HTML. An extractor is always the
first choice for who may see a page.

**Middleware for one folder.** For what is not a decision about the visitor (a rate limit,
headers every answer in a section carries, a cookie fix-up), put a `middleware.rs` beside
the folder's `page.rs` or `layout.rs`. It exports one function, which gets the folder's
router and returns it with layers added:

```rust
// src/app/admin/middleware.rs: everything under /admin
use axum::{Router, middleware::from_fn};

pub fn middleware(router: Router<crate::AppState>, state: &crate::AppState) -> Router<crate::AppState> {
    router
        .route_layer(from_fn(private))                                  // any tower layer works the same way
        .route_layer(from_fn_with_state(state.clone(), count_requests)) // a layer that needs the state
}

async fn private(request: Request, next: Next) -> Response { ... }
async fn count_requests(State(state): State<crate::AppState>, request: Request, next: Next) -> Response { ... }
```

The signature is always these two arguments; ignore `state` (`_state`) when the layer
does not need it.

- It covers every route in its folder and below (`page`, `post` and the other methods,
  pages in subfolders), and nothing else. For one page, the page's own folder is the
  scope. `examples/notes/src/app/admin/middleware.rs` is the example.
- Order: a subfolder's middleware runs inside its parent's; each folder's middleware runs
  inside that folder's layout. So a `Page` the middleware answers with (a 429 page) is laid
  out like any page, and a `cache-control: no-store` it sets turns off the validator.
- Use `route_layer`, not `layer`: it applies to the routes only, and at the root it keeps
  the 404 fallback out.
- It gets the `AppState` that was passed to `app::router(&state)`, by reference, so a layer
  built with `from_fn_with_state` can hold a clone of it. The state is still applied to the
  router by you, with `.with_state(state)`, after `app::router(&state)`.
- A `middleware.rs` with no `page.rs` in or below its folder fails the build, naming it.

For the whole site (security headers, logging, compression), add tower layers in
`main.rs` as in any axum app.

`.head(...)` is how a page adds its own scripts, stylesheets or link tags to the document's
`<head>`. It takes an `rsx!` block (anything `Renderable`), and can be called more than
once. A `String` is text and is escaped; for trusted markup wrap it in
`Raw::dangerously_create(html)`.

## Layouts

After a layout runs, the response extensions retain the updated `Meta`, including
the request path and status, even when the layout adds nothing to the head.

`layout.rs` exports `layout`. It gets the page's `Meta` and the already-rendered inner
HTML as `&Markup`, and returns anything `Renderable` (or a `Layout`, below). The root
layout writes the whole document.

| `Meta` field | |
|---|---|
| `title: String` | From `Page::new` |
| `description: Option<String>` | From `.description(...)` |
| `noindex: bool` | From `.noindex()` |
| `status: StatusCode` | The response's status: `meta.status == StatusCode::NOT_FOUND` on the 404 page. |
| `path: String` | The request path, such as `/privacy`. For canonical URLs and current-link styling. |
| `head: Markup` | Markup from a page's or nested layout's `.head(...)`, empty if none. The root layout must emit it: `(&meta.head)`. |
| `meta.get::<T>() -> Option<&T>` | A value the page gave with `.with(value)`, if any. See below. |
| `meta.require::<T>() -> &T` | The same, for a value every page under the layout must give: panics if it did not. |

`Markup` is the framework's type for markup it has already rendered. Write it with
`(children)` or `(&meta.head)` in `rsx!` and it is inserted as is; nothing else can build
one, so no request data reaches a layout as unescaped markup by mistake.

The layouts run as a layer on `app::router(&state)`, including its fallback (the 404 page).
Routes you add to it afterwards in `main.rs` (`.route`, `.merge`, `.nest_service`) are not
wrapped.

What the layout layer does to a response: a response that carries a `Page` has its status,
headers and response extensions kept, its body read into one buffer and replaced by the
layout's HTML, and its `content-length` dropped (the router sets the new one). Responses
that are not pages (redirects, JSON, files, a `Response` you built) pass through untouched,
body and all.

```rust
use sorta_next::prelude::*;

pub fn layout(meta: &Meta, children: &Markup) -> impl Renderable {
    rsx! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <title>(meta.title)</title>
                <link rel="canonical" href={ "https://example.com" (meta.path) }>
                (&meta.head)
            </head>
            <body><main>(children)</main></body>
        </html>
    }
}
```

A layout builds with `rsx!`, not `rsx_borrow!`: `&Meta` and `&Markup` are `Copy`, and `rsx!`
owns any `let` binding the layout computes first (a full title, a canonical URL).

A layout cannot take extra props from a page. A nested layout that needs something in
`<head>` returns a `Layout` instead; the markup is appended to `meta.head` after the page's
own:

```rust
pub fn layout(meta: &Meta, children: &Markup) -> Layout {
    Layout::new(rsx! { <article>(children)</article> })
        .head(rsx! { <link rel="stylesheet" href="/docs.css"> })
}
```

**What a layout reads decides `.prerender()`.** A layout runs for every page under it, so what
it reads is part of each of those pages. A layout that reads the request (`meta.path` is
fine, since a page is one path), the clock, an environment variable or a `static` that
changes while the server runs makes its pages differ between requests: none of them may
be `.prerender()`ed. One that reads only constants, or settings fixed before export (the
origin, the year at export time), is safe, and the export freezes them (see Static pages).

To share a wrapper between pages without changing their URLs, put them in a group: a
directory named in parentheses, such as `(policy)`, with its own `layout.rs`.

### Data for layouts

A layout is a plain function: it sees only `Meta` and the markup. A page hands it anything
else through `.with(value)`, stored by type; the layout reads it with `meta.get::<T>()`.
Use a type of your own for each thing, so values cannot clash; a later `.with` of the same
type replaces the earlier one. Any `Clone + Send + Sync + 'static` type works.

```rust
// src/components.rs (or wherever the site keeps shared types)
#[derive(Clone)]
pub struct OgImage(pub &'static str);

// src/app/privacy/page.rs
Page::new("Privacy", rsx! { ... }).with(OgImage("/og/privacy.png"))

// src/app/layout.rs: every page gets the site's image unless it gives its own.
let image = meta.get::<OgImage>().map_or("/og/default.png", |image| image.0);
// <meta property="og:image" content={ (crate::origin()) (image) }>
```

**`get` or `require`.** Use `get` for a value with a sensible site default (the OG image
above). Use `require` for one the layout cannot do without, such as the stylesheet and
script tags for the kind of page:

```rust
// src/app/layout.rs
let shell = meta.require::<Shell>();   // every page must give `.with(Shell { ... })`
```

A page that forgets it panics when rendered, with a message naming the type and the
request path and saying to add `.with(...)`, so any test that fetches the page (a snapshot,
`get(...)` and a status check) fails at once instead of shipping a page with no CSS.
Nothing checks it at compile time.

Settings for the whole site that a layout needs (the origin for canonical URLs, say) are
not per page: keep them in a `static`, set once in `main` before serving, and read them
from the layout.

```rust
// main.rs
static ORIGIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
pub fn origin() -> &'static str { ORIGIN.get().map_or("http://127.0.0.1:4020", String::as_str) }
// in main(): ORIGIN.set(std::env::var("ORIGIN").unwrap_or_default()).ok();
```

### Document and sharing tags

A root layout can call `metadata::Site::render(origin, meta)` inside `<head>`.
Supply a trusted HTTP(S) site origin. The default canonical and Open Graph URLs use
that origin and `meta.path`. Place `(&meta.head)` separately where the layout needs it.

```rust
use sorta_next::metadata::{Image, OpenGraph, Site};

const METADATA: Site<'static> = Site {
    title_template: Some("{title} | Example"),
    description: Some("About Example"),
    image: Some(Image { url: "/sharing.png", alt: None, dimensions: Some((1200, 630)) }),
    open_graph: Some(OpenGraph { kind: Some("website"), site_name: Some("Example"), locale: None }),
    twitter_card: Some("summary_large_image"),
};

// In the root layout's <head>:
// (METADATA.render("https://example.com", meta))
// (&meta.head)
```

Use `Page::with(metadata::Overrides { ... })` to supply page choices. The single
document title uses `Meta::title` and the optional template, or the page title as written
with `absolute_title: true`. Sharing titles, descriptions and images use a channel override
first, then the resolved page value and its site fallback. A replacement image supplies
its own alt text and dimensions.

`Field::Omit` suppresses a value without falling back. Set `canonical` and `og_url`
independently. Use `.noindex()` to control indexing and sitemap discovery, and set
`Overrides::nofollow` to ask crawlers to avoid following links. The renderer combines
both directives in one robots tag when needed. Use `Site::render_with_explicit_robots`
to write both choices out on every page, including `index, follow` for the defaults.
A page with only `nofollow` remains eligible for the sitemap. For a private page,
explicitly omit any inherited description, canonical and sharing channels it should leave
out, and give it a public-safe title. URL and image overrides can be root-relative or
absolute HTTP(S) URLs. The renderer emits its own tags only. Keep custom head tags in
the caller and remove any duplicate title or sharing tags when opting in.

## Document scripts

Pages and nested layouts can call `.scripts([Script::new(src, placement, kind, loading)])`
to request external scripts. Use a root-relative or HTTP(S) URL. Repeated calls append.
The root layout calls `sorta_next::scripts::render(meta, &root_scripts)?` in a fallible
helper or handles its error before constructing the document. Place `scripts.head`
inside the head and `scripts.body` where the body scripts should run.

Root declarations come first, followed by page declarations and nested layout declarations
from the innermost out. The first identical declaration wins. A URL with a different
placement, kind or loading setting reports a conflict across the whole document. Classic
scripts support default timing, defer or async. Modules use default timing (deferred)
or async. Explicit defer on a module is an error.

Place `meta.head`, module preloads and any app-owned script markup separately. Only typed
declarations participate in deduplication. The application owns CSP, vendor configuration,
consent, attribution and any client behavior.

## Exact redirects

Build a `sorta_next::redirects::Table` once with the app's old paths, using
`Rule::page(old, new, Status::Permanent, Query::Preserve)` for a local page.
Pass a live-path check such as `|path| app::FIXED_PATHS.contains(&path)` to
`Table::new`. Include app-owned dynamic routes and files in that check when
they could overlap the table. Duplicate sources, invalid paths, live sources,
unknown local destinations and local targets that redirect again are errors.

For moved files, use `Rule::moved_file(old, assets_origin, new, status, query)`
with a distinct trusted HTTP(S) origin from app configuration. Both paths start
with one slash and contain no query, fragment or dot segments. Use percent
encoding for spaces and non-ASCII characters. The external file host owns its
own destinations.

Call `table.resolve(method, uri)` from the site's serving layer. It returns a
status and location for exact GET or HEAD matches. Choose `Status::Temporary`
(307) or `Status::Permanent` (308) and `Query::Preserve` or `Query::Drop` for
each rule. Preservation keeps the raw query, including order and repeated keys.
The site owns API precedence, slash normalization, headers and write responses.

## Components

A component is a function marked `#[component]`. The tag is the function name in PascalCase.

```rust
#[component]
pub fn card<'a, R: Renderable>(
    title: &'a str,                    // required
    href: Option<&'a str>,             // optional: an Option prop may be left off the tag
    #[default] compact: bool,          // optional: Default::default()
    #[default("text")] kind: &'a str,  // optional: this value
    children: &R,                      // what is written between the tags
) -> impl Renderable {
    rsx! { <section class="card"><h2>(title)</h2>(children)</section> }
}
```

```rust
use crate::components::Card;                 // a tag is a bare name: import it first

<Card title="Plain" />                       // error: `<Card>` needs children
<Card title="Plain">"Body"</Card>
<Card title=(&post.title) href=(&url) compact=true>"Body"</Card>
```

- An `Option<T>` prop is set with a plain `T`: `href="/x"`, not `href=(Some("/x"))`.
  To pass an Option through, use the `maybe_` setter: `maybe_href=(post.url.as_deref())`.
  Neither `href=(option)` nor `href=[option]` (the form an HTML attribute takes) works.
- Document a prop with `///` on its parameter. rustc refuses doc comments on function
  parameters, so the macro moves them onto the generated struct's field and the builder's
  setter, where rustdoc and an editor's hover show them.
- A component may have any number of props: the macro allows `clippy::too_many_arguments`
  on its function, since every caller names each prop at the tag.
- Prop values are a literal (`"x"`, `true`, `3`), a bare variable name, or `(any expression)`.
  The `{ "/notes/" (id) }` form is for HTML attributes only; for a prop, write
  `href=(&format!("/notes/{id}"))`.
- A tag cannot be a path: `<components::Card>` does not work. `use` the component.
- Markup as a prop: take `header: &H` with `H: Renderable`, pass `header=(rsx! { <b>Hi</b> })`.
- Borrowed props need a named lifetime: `&'a str`, `&'a Post`. A prop written `&T` with no
  lifetime is stored by value (that is how `children: &R` works).
- A missing, misspelled or wrongly typed prop is a compile error at the tag, and so are
  children given to a component with no `children` prop. The messages name the tag:
  ``error: `<Card>` is missing the required prop `title` ``.
- For a prop with a fixed set of values, take an enum, not a string, so a wrong value does
  not compile: `<Icon name=(IconName::Clock) />`.
- A component whose element varies (a `<section>` or a `<div>`) has no dynamic tag name in
  rsx: take an enum and `@match` it, writing the markup once per arm.
- A component that needs a client script renders its own
  `<script type="module" src=(crate::scripts::NOTE_FORM)></script>` next to its markup.
  A browser runs a module once per URL, however many tags name it, so a page with three
  forms loads the script once. `examples/notes`'s `NoteForm` is the example.

### Responsive images

Use `sorta_next::image::Image::new(src, alt, width, height)` for a lazy image with a
fallback URL. Pass `""` for decorative alt text. Set `eager` and `high_priority`
independently when needed, and set `class` or `style` for placement.

```rust,ignore
use sorta_next::image::{Candidates, Image};

let hero = Image {
    candidates: Some(Candidates::Widths(&[(small_url, 640), (large_url, 1280)])),
    sizes: Some("100vw"),
    eager: true,
    high_priority: true,
    ..Image::new(large_url, "A guide dog in training", 1280, 720)
};
let hero = hero.render()?;
let page = rsx! { <header>(hero)</header> };
```

Use `Candidates::Density(&[(one_url, 1.0), (two_url, 2.0)])` for density choices.
Each list requires positive, unique descriptors and pre-escaped URL tokens (for example,
use `%20` for a space in a URL). Supply nonblank `sizes` only for width candidates.
`render()` checks the declaration and escapes HTML attributes. For an app-owned
`<picture>`, use `candidates.srcset()?` in an RSX attribute on `<source>` to reuse the
same list. The app selects and authorizes URLs, sets the sizes and media rules, and
provides the image files.

## rsx syntax

HTML tags, with these differences from HTML and JSX:

| Want | Write |
|---|---|
| A Rust value (escaped) | `(expr)` |
| Text | `"Quoted text."` Bare words work only without punctuation: `<h1>Book a call</h1>` |
| A space between text and a value | Put it in the string: `"Hello " (name)`. Whitespace between nodes is dropped. |
| A space between two elements | `<a href="/a">"A"</a> " " <a href="/b">"B"</a>`. No whitespace is kept between elements either: a newline between `</button>` and `<a>`, or between a `<label>` and its `<input>`, renders as nothing, where HTML would draw a space. Inside a flex or grid container, or between block elements, it does not matter. Write `" "`, not `&nbsp;` (`Raw::dangerously_create("&nbsp;")` or `"\u{a0}"`): a non-breaking space keeps the two elements on one line, so they no longer wrap on a narrow screen. |
| An attribute built from parts | `href={ "/book/" (slug) }` |
| An attribute from a value | `class=(classes)` |
| An attribute only when true | `required[is_required]`, `hidden[!open]` |
| An attribute only when `Some` | `title=[maybe_title]` |
| `data-*`, `aria-*` | As in HTML: `data-kind="x" aria-label="Close"` |
| Void elements | `<br>`, `<input name="q">`, `<meta charset="utf-8">`, no closing slash needed. Every other tag, and every component, must be closed (`</p>`) or self-closed (`<path d="..." />`). |
| Conditionals | `@if cond { <b>yes</b> } @else { <i>no</i> }`, `@if let Some(x) = opt { ... }` |
| Loops | `@for item in &items { <li>(item.name)</li> }`, over something you can borrow (`&vec`, `&array`). The block renders through an `Fn` closure, so it cannot consume an iterator: `.collect::<Vec<_>>()` it first. |
| An element chosen at run time | No dynamic tag names: `@match kind { Kind::Section => { <section>...</section> } Kind::Div => { <div>...</div> } }` |
| Match | `@match n { 1 => { <b>one</b> } _ => { <i>other</i> } }` |
| A local | `@let total = a + b;` |
| Trusted HTML from a string | `(Raw::dangerously_create(html))` |
| The doctype | `<!DOCTYPE html>` as the first thing in the block |

- Element and attribute names are checked: a misspelled attribute does not compile.
- A tag left open or closed by the wrong tag is an error at the opening tag:
  ``error: `<p>` is not closed: found `</div>` where `</p>` was expected``.
- No inline script, at compile time (a Content-Security-Policy without `'unsafe-inline'`
  blocks it in the browser): a `<script>` with no `src` (unless its literal `type` is
  `"application/json"` or `"application/ld+json"`, data a browser never runs), any `on*`
  attribute (`onclick`), and a `javascript:` URL written literally in `href`, `src`, `action`
  or `formaction` are errors that say to use a `.js` file under `scripts/`
  (`src=(scripts::NAME)`). `type="importmap"` is executable as far as CSP is concerned, so
  it is refused too. `Raw::dangerously_create` is the deliberate way around it.
- Open Graph tags work as in HTML: `<meta property="og:title" content=(title)>`.
- Inline SVG works for `svg`, `g`, `defs`, `path`, `circle`, `ellipse`, `rect`, `line`,
  `polyline` and `polygon`. Close them explicitly: `<path d="..."></path>`. For any other
  SVG element, keep the SVG as a string and emit it with `Raw::dangerously_create`.
- An element or attribute the checker rejects but HTML allows can always be written as a
  raw string the same way.
- `rsx!` takes ownership of every variable it names, even one used only in
  `(x.is_some())` or `(x.len())`, because the block is rendered later. `rsx_borrow!` only
  borrows them. When you need a value after the markup, bind what the markup uses first
  (`let count = items.len();`), or name a reference (`let items = &items;`), or use
  `rsx_borrow!` in a page; use `rsx!` in a component when the block uses a local
  variable, since the block outlives the function body.

## When the compiler says

| Message | Cause | Fix |
|---|---|---|
| `` `<X>` is missing the required prop `p` `` | | Add `p=...` to the tag. |
| `` `<X>` needs children `` / `` does not take children `` | | Write `<X>...</X>`, or `<X />`. |
| `no method named `p` found for struct `XBuilder`` | Unknown prop | Check the component's parameters; the compiler suggests the nearest name. |
| `` `<p>` is never closed `` / `` is not closed: found `</div>` `` | | Close the tag. Only void elements (`<br>`, `<input>`, `<meta>`...) may stay open. |
| A page shows its HTML as visible text (`&lt;p&gt;...`) | A `String` of markup went to `Page::new`, `.head` or `(...)`: strings are text, and escaped | Pass an `rsx!` block, or wrap trusted markup in `Raw::dangerously_create(html)`. |
| ``expected `&Markup`, found `&str` `` (or `String` returned) from `layout` | A layout still has the 0.0.1 signature | `pub fn layout(meta: &Meta, children: &Markup) -> impl Renderable`, and write `(children)`, `(&meta.head)`. |
| `` `{` is not valid here `` | JSX habit, or `if`/`for` without `@` | `(expr)` for a value; `@if`, `@for`, `@match` for control flow. |
| Two links, buttons, or a label and its field touch with no gap in the browser | `rsx!` keeps no whitespace between elements | Write `" "` between them: `</button> " " <a ...>`. Not `&nbsp;`, which stops them wrapping. |
| `` a `<script>` without `src` ... is inline script `` | Code or an import map inline | Move the code to `scripts/name.js`; write `<script type="module" src=(crate::scripts::NAME)></script>`. Inline JSON data: `type="application/json"` or `"application/ld+json"`. |
| `` `onclick` is an inline event handler `` (any `on*`) | An event handler attribute | Mark the element (`data-action="..."`) and add the listener in a script under `scripts/`. |
| `` a `javascript:` URL in `href` is inline script `` | `href="javascript:..."` | A real URL, or a `<button type="button">` with a listener in a script. |
| `` a component prop does not take `[...]` `` | `href=[option]` on a component | `maybe_href=(option)`. |
| ``expected `&str`, found `Option<&str>` `` at a prop, with a hint to add `.expect(...)` | An `Option` given to an `Option` prop's plain setter (`href=(option)`) | `maybe_href=(option)`. Do not take the hint. |
| `unexpected token: text with punctuation must be quoted` | `<p>Hello, world.</p>` | `<p>"Hello, world."</p>` |
| `a component prop takes a literal, a variable or `(expr)`` | `href={ "/x/" (id) }` on a component | `href=(&format!("/x/{id}"))` |
| `cannot find value `foo` in this scope`, pointing at a tag | `<foo>` is not an element the checker knows | Fix the name; for a real but unlisted element (`<use>`, `<foreignObject>`), emit it with `Raw::dangerously_create`. |
| `cannot find value `components`` / `expected type, found module` at a tag | `<components::Card>` | `use crate::components::Card;` then `<Card>`. |
| `no associated function or constant named `hx_get` found for struct `sorta_next::elements::div`` | An attribute HTML does not define on that element | Fix the name (the compiler suggests one). `data-*` and `aria-*` always work. For others, see below. |
| `expected `&str`, found `String`` at a prop | | Borrow it: `title=(&post.title)`. |
| `closure may outlive the current function, but it borrows `x`` (with a wrong hint to add `move`) | `rsx_borrow!` in a component, using a local | Use `rsx!` there. |
| `use of moved value: `x``, with "variable moved due to use in closure" under `x` inside the markup and "value moved into closure here" under the whole `rsx!` | `rsx!` moves every variable it names into its block, even in `(x.is_some())`; the later use of `x` is the error | In order of preference: bind what the markup needs before it (`let logged_in = x.is_some();`, a copy or a `&str`) and name that; or take a reference first (`let x_ref = &x;` and name `x_ref`); or use `rsx_borrow!`, if the block is rendered before `x` goes away (a page body, not a component's return). Clone only a value the markup must own. `crates/sorta-next/tests/ui/pass/values_used_after_rsx.rs` shows all three. |
| `cannot move out of `x` because it is borrowed` near `rsx!` | `rsx_borrow!` borrowed `x`, then `x` was moved | Render (or return) the block before moving `x`, or move a clone. |
| `cannot find `not_found` in `app`` | No `src/app/not_found.rs` | Add it. |
| `error[E0507]: cannot move out of ..., a captured variable in an `Fn` closure`, pointing at a whole `rsx!` block | `@for x in some_iterator` | Collect it into a `Vec` first and loop over `&vec`. |
| `cannot find value `FOO` in module `scripts`` | No `scripts/foo.js`, or the name is spelled differently | The constant is the file's path, upper-cased, with `_` for `/`, `-` and `.`: `scripts/forms/enhance-form.js` is `FORMS_ENHANCE_FORM`. |
| A test panics: `GET /x answered with a `Page` that no layout wrapped` | A route in `main.rs` returned a `Page` (often `not_found()`) | Move the handler into `src/app/.../page.rs` returning `Response`; see "A page that may not exist". |
| `cannot find type `AppState` in the crate root` | | Define `pub struct AppState` in `main.rs`. |
| ``cannot find `sorta_next` in the list of imported crates`` | `sorta-next` missing from `[dependencies]`, or renamed | Add `sorta-next = "0.0.10"` under its own name. |
| `` this function takes 1 argument but 0 arguments were supplied `` at `app::router()` | 0.0.1 call | `app::router(&state)`. |
| ``sorta-next-build: the crate `x` has no .../src/app folder`` | `build.rs` calls `generate()` before `src/app` exists | Create `src/app` with a `page.rs`. |
| A test panics: ``the page at /x gave no `my_site::Shell`, which its layout requires`` | The page forgot `.with(Shell { ... })` | Add `.with(...)` to that page's `Page`. |
| `tailwindcss not found` | | `just setup` in the workspace root. |
| `sorta-next-build: .../middleware.rs wraps no page` | A `middleware.rs` in a folder with no `page.rs` in or below it | Move it beside the pages it is for, or delete it. |
| `two pages map to the URL /x` | A page and a `(group)` page collide | Move or rename one. |
| The page shows with no styles or no `<html>` | A `Page` returned from a route in `main.rs` | Move the handler into a `page.rs`. |
| A page is stale after a change (the old text, the old stylesheet URL) | `SORTA_NEXT_EXPORT_DIR` points at an export from an older build | Run `<site> export <dir>` again with the new build and restart the server. Check: an exported response's `etag` is strong (`"..."`), a rendered one's weak (`W/"..."`). |
| `<path> is marked .prerender() but answered 404` (or a redirect) from `export` | A prerendered page that can fail | Remove `.prerender()` from that page. |
| `refusing to export into <dir>: it is not empty and has no .sorta-next-export file` | Wrong directory | Export into a new or empty directory, or the one an earlier export wrote. |
| `sorta_next::exported::serve: cannot use <dir>: ... not an export directory` (a panic at startup) | `SORTA_NEXT_EXPORT_DIR` names a directory no export wrote | Point it at the directory `<site> export` wrote. |
| `sorta_next::exported::serve: the export directory <dir> does not exist` (a panic at startup) | `SORTA_NEXT_EXPORT_DIR` is set but the export was never run there | Run `<site> export <dir>` before starting the server, or unset the variable to render every page. |

To allow an attribute the checker does not know (a library's `hx-get`, say), declare it
once in the site and import the trait where it is used:

```rust
use sorta_next::prelude::*;

#[allow(non_upper_case_globals)]
pub trait HtmxAttributes: GlobalAttributes {
    const hx_get: sorta_next::Attribute = sorta_next::Attribute;
}
impl<T: GlobalAttributes> HtmxAttributes for T {}
```

## Everything else is axum

```rust
let state = AppState { ... };
let router = app::router(&state)                 // the generated pages
    .route("/contact", post(contact))            // a form: a plain handler
    .nest_service("/assets", ServeDir::new(...)) // a folder of static files
    .route_service("/favicon.ico", ServeFile::new(...)) // one file at a root URL
    .with_state(state);
```

`crate::AppState` must exist, since the generated router is a `Router<AppState>`. It holds
what handlers share (a database pool, API clients); pages take it as `State<AppState>`.

Client scripts are not static files: see Scripts. `static/` (served by `ServeDir`) is for
images, fonts and other files whose names you control. `env!("CARGO_MANIFEST_DIR")` is the build
machine's path, so a binary deployed elsewhere (a Docker image's last stage) needs the
folder copied in and its path passed at run time, such as an environment variable read in
`main.rs` that defaults to `concat!(env!("CARGO_MANIFEST_DIR"), "/static")`. The stylesheet
and scripts are embedded and need neither.

## Sitemaps, robots.txt and security.txt

The framework supplies all three from a few facts about the site. `build.rs` generates
`app::crawl(origin)`, a `sorta_next::crawl::Crawl` already holding `app::FIXED_PATHS`; add the
facts and `install` it on the finished router (state applied) before `validators()` and
`compression()`:

```rust
let router = app::router(&state)
    .merge(/* assets, ServeDir, your own routes */)
    .with_state(state);
let router = app::crawl("https://example.com")
    .disallow("/api/")                      // robots.txt: a Disallow line, repeatable
    .exclude(["/thanks"])                   // indexable pages the sitemap leaves out
    .security("security@example.com")       // security.txt: Contact (an address or a URI)
    .security_policy("https://example.com/security")  // optional Policy line
    .install(router)
    .layer(sorta_next::validators())
    .layer(sorta_next::compression());
```

`install` adds the crawler routes to the router and nothing else, so the result can be merged into
a larger router that sets its own fallback afterwards (a `ServeDir`, the 404 page) and every
page still answers. Add a custom `get` route such as `/robots.txt` before `install`.
With `validators()`, HEAD on a stable framework file returns the GET validator and
uncompressed length with an empty body, even through a nested router.

- **`/robots.txt`**: `User-agent: *`, the `disallow` lines, and `Sitemap: <origin>/sitemap.xml`.
  `text/plain`.
- **`/sitemap.xml`**: `application/xml`, one `<url><loc>` per line, `origin + path`. It lists
  every fixed page that answers `200`, minus `exclude`, and leaves out a page that is
  `.noindex()` or sent `x-robots-tag: noindex`. The 404 is not a fixed page, so it is never
  listed. There is no table to keep: a new page is listed.
  - What it reads is `Page::noindex()` and the `x-robots-tag` header, nothing else. A page
    whose *layout* decides `<meta name="robots" content="noindex">` (from the path, say) is
    still listed: that page must call `.noindex()`, or be named in `exclude`.
  - `exclude` is for a page that crawlers may index but the sitemap should not list (a
    thank-you page robots.txt blocks). A `.noindex()` page needs no `exclude`: a page reached
    only from an email, such as `/manage`, is left out already.
  - Concurrent first requests share one scan of the fixed pages outside `exclude`. The
    router remembers the first successful list.
    While any of them answers a server error the sitemap answers `503` (and tries again on
    the next request), rather than being shorter. A page with a database behind it makes the
    sitemap depend on the database at that first request.
  - Pages with parameters (`/blog/[slug]`, a listing) are added with `sitemap_extra`, read at
    every request:

    ```rust
    .sitemap_extra({
        let state = state.clone();
        move || { let state = state.clone(); async move { state.listing_paths().await } }
    })   // Vec<String> of paths such as "/listings/42"
    ```
  - Pass only public URLs as extras. They are already curated by the site, so Crawl
    does not render those pages or check their indexing metadata.
  - There is no `changefreq` or `priority` (search engines ignore them), and no limit
    handling: split a sitemap yourself past 50,000 URLs.
- **`/.well-known/security.txt`** (RFC 9116): only when `security` is called. `Contact`,
  `Expires` (335 days after the request, to the second, no milliseconds), `Policy` if given,
  optional `Preferred-Languages` from `.security_languages("en, es")`, and `Canonical`.
  If the site already serves its own sitemap and robots.txt, use just the renderer in a
  `get` handler. Call it per request so the expiry stays fresh. Without a contact it returns
  `None`.

  ```rust
  async fn security_txt() -> impl axum::response::IntoResponse {
      sorta_next::crawl::Crawl::new("https://example.com")
          .security("security@example.com")
          .security_languages("en")
          .security_txt()
          .expect("security contact configured")
  }
  ```
- **Your own route wins.** A request for a crawler path goes to the router first, and
  the framework answers only a `404`. A site that keeps a hand-written `robots.txt` (a group
  per crawler), a `get` route, or a file in a `ServeDir` fallback keeps it, and the framework
  supplies whichever paths the site does not have. The one thing that cannot share a
  path with the framework's route is a `route_service` or `nest_service` at exactly that
  path: `install` panics at startup saying so. Serve that file with `get(handler)`.
- **Layer order.** `validators()` (the weak `ETag` and 304) and `compression()` wrap what is
  in the router when `.layer` is called. Call them after `install`, and after everything that
  should be covered is merged in. A route merged in afterwards, including a site's own
  `robots.txt`, is outside them and has no `ETag`:

  ```rust
  Router::new().route("/robots.txt", own).layer(validators()).merge(pages) // pages: no ETag
  ```
- **Sitemap mappings.** Opt in with `sitemaps`, which replaces the default
  `/sitemap.xml` mapping. List paths share one fixed-page scan and each reads fresh extras.
  An index names a list. A 308 redirect names a list or index directly. Check the public
  redirect chain separately if the edge rewrites any of these paths.

  ```rust
  use sorta_next::crawl::{Crawl, Sitemap};

  let crawl = Crawl::new("https://example.com").sitemaps(&[
      ("/sitemap.xml", Sitemap::Index("/sitemap-0.xml")),
      ("/sitemap-0.xml", Sitemap::List),
      ("/legacy-sitemap.xml", Sitemap::Redirect("/sitemap.xml")),
  ]).robots_sitemap("/sitemap.xml");
  ```

  Use unique literal root-relative paths, without trailing slash, query, fragment or
  percent escapes. Installation fails for a missing destination or a redirect to a
  redirect. The advertised path must be configured, and a site's custom robots.txt
  still controls its own crawler policies. `nofollow` alone does not exclude a page.
- **A test of the URL set** (the sitemap lists what you decided, and a new page fails until
  you look at it):

  ```rust
  #[tokio::test]
  async fn sitemap_lists_these_pages() {
      let sitemap = sorta_next::testing::get(&crate::router(), "/sitemap.xml").await.text();
      let mut urls: Vec<&str> =
          sitemap.lines().filter_map(|line| line.strip_prefix("<url><loc>")?.strip_suffix("</loc></url>")).collect();
      urls.sort();
      assert_eq!(urls, [
          "https://example.com/", "https://example.com/about", "https://example.com/privacy",
      ]);
  }
  ```
- `export` automatically visits `robots.txt`, `/sitemap.xml` and `security.txt`.
  It writes the static robots and sitemap representations. Add other fixed sitemap XML
  paths with `Routes::file`. Leave redirects and lists with `sitemap_extra` to the
  router so redirects keep their HTTP status and dynamic extras stay fresh. An index
  can be exported even when its child list is dynamic.

## Scripts

Client scripts are plain `.js` files (ES modules) in `scripts/`. There is no TypeScript or
bundling step. `sorta_next_build::scripts("scripts")` in `build.rs` embeds every `*.js` under it
(recursively; `*.test.js` files are left out) in the binary, with brotli and gzip copies
made at build time, and writes `scripts.rs`:

- `scripts::PREFIX` is `/scripts.<hash>`, one hash over every file: any change to any
  script changes every URL, so they are cached forever, and a module imports another by
  relative URL (`import { x } from "./picker.js"`).
- One constant per file holding its URL, the path upper-cased with `_` for every other
  character: `scripts/booking.js` is `scripts::BOOKING`, `scripts/forms/enhance-form.js` is
  `scripts::FORMS_ENHANCE_FORM`. A wrong name does not compile; two files that map to one
  name fail the build, naming both.
- `.merge(sorta_next::assets::routes(scripts::ASSETS))` in `router()` serves them, exactly as the
  stylesheet: `cache-control: public, max-age=31536000, immutable`, brotli or gzip by
  `Accept-Encoding`, a strong `ETag` and `304`. `sorta_next::compression()` leaves them alone.

Nothing runs inline: `rsx!` refuses a `<script>` without `src`, `on*` attributes and
`javascript:` URLs at compile time (see rsx syntax), so a strict Content-Security-Policy
(`script-src 'self'`) holds.

Load a script where it is needed: a component renders its own tag (see Components), a page
uses `.head(rsx! { <script type="module" src=(crate::scripts::BOOKING)></script> })`.

### A bundler instead

The framework's position, in one place: plain `.js` modules in `scripts/`, handled as
above, are the built-in path, and the only one. A site that needs TypeScript, npm packages
or bundling may keep its own bundler (Vite, esbuild, ...) instead, and the framework stays
out of it:

1. The bundler writes hashed files and a manifest (`dist/.vite/manifest.json`, say) into a
   folder of the site. Do not call `sorta_next_build::scripts`.
2. Serve that folder as static files in `main.rs` (`tower_http::services::ServeDir`, with
   a long `cache-control` for the hashed names), as any other files.
3. Read the manifest (in `build.rs`, or at startup) into the `<script type="module" src=...>`
   and `<link>` tags each entry needs, and hand them to the layout as data:
   `Page::with(Entry("booking"))` from a page, or a field of `AppState`, read by the root
   layout and emitted in `<head>`.

Nothing more is built in: no manifest reader, no dev-server proxy, no hot reload.

## Static pages and compression

Every page is a request handler and is rendered per request; that is the default and the
normal case. Static is only an optimisation, declared on an ordinary page:

```rust
pub async fn page() -> Page {
    Page::new("Privacy", rsx! { ... }).description("...").prerender()
}
```

`.prerender()` says "this page is the same for every request". It changes nothing about the
response: without an export, the page renders per request like any other. With one, the
server answers it from files written at build time, compressed once at the best level.
Removing `.prerender()` makes the page dynamic again; nothing else changes.

Keep pages dynamic if they depend on state, a database, cookies, headers, the clock
or the query string.
A route like `/news/[slug]` can be static for each concrete URL if the content is fixed
at build time. Include each URL alongside `app::FIXED_PATHS` in `Routes::new(&paths)`.
Automatic discovery skips parameters.
`/` in `examples/notes` lists notes, so it is not marked; `/login` and the GET of `/new` are.
A page with a `post` handler can be marked: only its GET is exported, and POST still runs
the handler, which may re-render the form with errors.

- **Export:** `cargo run --release -p <site> -- export <dir>` renders, in-process, every URL in
  `app::FIXED_PATHS` (each `page.rs` without a `[param]` or `[...rest]` segment) and writes
  each response marked `.prerender()` as `<dir>/<path>/index.html` (`/` is
  `<dir>/index.html`), with `index.html.br` (brotli 11) and `index.html.gz` (gzip 9) beside
  it. It prints one line per file, `exported` or `skipped`. A marked page that does not
  answer 200 is an error, and nothing is changed. The directory ends up holding this export
  only: an earlier export's files are deleted, and a directory that is not empty and has no
  valid `.sorta-next-export` marker is refused. Export and serving verify its first line.
  Export checks for file and directory conflicts, including compressed copies, before
  clearing the old export. Reserve the marker name and leave `index.html` to pages.
  To protect a known set of pages and files, pass
  `Routes::new(app::FIXED_PATHS).require_paths(["/", "/about", "/sitemap.xml"])` to
  `export`. It checks the planned output before clearing the directory. Missing URLs,
  skipped required routes and zero-byte required pages fail together. This does not add
  routes. A write failure after the check can still leave an incomplete directory.
- **Response policy.** Files do not carry arbitrary response headers. Export refuses
  responses with `Set-Cookie`, `X-Robots-Tag`, or `Cache-Control` containing `private` or
  `no-store`. Keep private routes dynamic. Apply shared headers outside `exported::serve`
  so they cover files, rendered responses and revalidation.
- **Serve:** with `SORTA_NEXT_EXPORT_DIR=<dir>`, `router()` wraps the site in
  `sorta_next::exported::serve(site, dir)`, which panics at startup on a bad directory. To
  handle that yourself (log and exit, say) and to learn what is served, open it first:
  `Dir::open(dir)?` returns an `io::Result`, and the `Dir` has `path()`, `paths()`, `len()`
  and `is_empty()` for a startup line (`serving 14 exported files from /srv/export`), then
  `dir.serve(site)`. It scans `<dir>` once at startup.
  To reject an incomplete package before listening, call
  `dir.require_paths(["/", "/about", "/sitemap.xml"])?` after opening it. Pass the exact
  paths the site promises to export, leaving out dynamic routes. The check lists missing
  originals and zero-byte pages together, using the existing index. Empty extra files and
  absent compression variants are allowed.
  A GET or HEAD for an exported
  path (query string ignored) gets the file: brotli, gzip or plain HTML by `Accept-Encoding`,
  with `content-length`, `vary`, `etag` (per encoding), `last-modified`, and `304` for a
  matching `If-None-Match`, or, without one, an `If-Modified-Since` no older than the file.
  Everything else goes to the router as usual: other methods, and paths not exported.
  Leave `SORTA_NEXT_EXPORT_DIR` unset in development and tests, so every page renders. Set to a
  directory that does not exist, or that no export wrote, the server refuses to start,
  naming it: a configured export is never silently ignored.
- **A file that cannot be read** (removed or unreadable since startup) falls back to the
  router, and the answer is unchanged. It carries the response extension
  `sorta_next::exported::ExportReadFailed`, for a site's own middleware outside `exported::serve`
  to count; the fallback still has its own `Meta`, so check this one first. Dynamic paths,
  other methods, export's own requests and a `304` (which opens no file) never carry it, so it
  does not show that every file is present.
- **An export freezes what the page and its layouts read.** The exported file holds
  everything the page *and every layout above it* computed at export time: the year in a
  footer, an environment variable, a setting from a `static`. Re-export on every deploy
  (and whenever those change). A layout that reads something that must be current on each
  request (the time, a feature flag, a cookie) rules out `.prerender()` for every page
  under it.
- **After changing a prerendered page**, export again and restart the server: the files are
  what is served, and the index is read only at startup.
- **Compression:** `.layer(sorta_next::compression())` in `router()` compresses rendered
  responses with brotli or gzip at tower-http's *fastest* level (brotli quality 0). It never
  re-compresses an exported file or an asset (they carry their own encodings), and skips
  images, fonts, video, audio, ranges, and anything already encoded, so it is safe as one
  layer over the whole site, a `ServeDir` of media included
  (`crates/sorta-next/tests/compression.rs` serves css, mp4, woff2, a range request and a
  `.gz` file through one). **The rule: fastest by default; raise it with
  `sorta_next::compression_level(q)` (0 to 11) only for a site with no CDN in front and
  memory to spare.** tower-http's own default level is brotli quality 4, not 11.

  See [compression measurements](#compression-measurements) for the memory and size tradeoff.
- **Caching headers** are the site's policy, not the framework's: the framework sets
  `cache-control` only on hashed assets (`immutable`). For pages, add one layer, outermost,
  after `exported::serve`, so it covers a page whether it is rendered or answered from a
  file (`tower-http` with its `set-header` feature):

  ```rust
  use tower_http::set_header::SetResponseHeaderLayer;
  let router = router.layer(SetResponseHeaderLayer::if_not_present(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=300")));
  ```

  `if_not_present` keeps the assets' `immutable` and anything a page set itself with
  `.header(...)`. A rendered page has a weak `ETag` and no `Last-Modified`; an exported one
  has a strong `ETag` and `Last-Modified`.
- **Behind Cloudflare** (measured on a site of all `.prerender()` pages and hashed assets,
  proxied):
  - Hashed assets pass through unchanged: the strong `ETag` is kept, the origin's brotli is
    kept, and `If-None-Match` is answered `304` at the edge.
  - HTML: Cloudflare strips the `ETag` (the strong per-encoding one on exported pages) and
    recompresses the body. `Last-Modified` survives, and `If-Modified-Since` gets a `304`
    from the edge, so exported pages still revalidate.
  - Not known: whether the weak `ETag` of a page rendered per request survives. Such a page
    has no `Last-Modified`, so if the tag is stripped too, it has no validator behind
    Cloudflare. No site with rendered pages has been checked.
  - With a "cache everything, respect origin headers" rule, pages are cached at the edge by
    their `s-maxage`; `no-store` answers (an API, the 404) bypass it.
- **Files besides pages:** `export(site(), app::FIXED_PATHS, dir)` also visits
  `/robots.txt`, `/sitemap.xml` and `/.well-known/security.txt` without being told. One is
  written, with its `content-type` recorded (and `.br`/`.gz` copies when smaller), if its
  response is marked `sorta_next::Prerender` ("the same for every request"); a `404` or an
  unmarked answer is left rendered per request. The routes `Crawl` supplies mark themselves
  when that is true:
  - `robots.txt`: always written.
  - `sitemap.xml`: written, unless `sitemap_extra` is set (its answer changes with the
    database, so a file would freeze it). A page that fails while the sitemap is built fails
    the export, naming `/sitemap.xml`.
  - `security.txt`: **never written.** Its `Expires` is the request's time plus 335 days, so
    a file would run out a year after the last deploy with nothing to say so. It stays
    rendered per request (the router answers it even when the export directory serves
    everything else), and the export report does not list it.
  - A route of your own at one of those paths is written when it marks its response, as
    `(axum::Extension(sorta_next::Prerender), [(CONTENT_TYPE, "...")], body)` does. Any other
    route (`/feed.xml`) is named: `Routes::new(app::FIXED_PATHS).file("/feed.xml")`; `file`
    writes whatever it answers, so it must answer `200` the same for every request. A path
    that is also a page is an error. `examples/calendar/src/main.rs` is the example.
- **Tests:** export into a `tempfile::tempdir()` and wrap `crate::router()` in
  `sorta_next::exported::serve` yourself, as `examples/notes/src/tests.rs` does; do not set the
  environment variable in a test.

### Running behind your own serving layers

The pages set `content-type`, a weak `ETag` (not on `no-store` pages), `vary: accept-encoding`
when compressed, and what `.header(...)` adds. They set no `cache-control` (add one layer,
above), no security headers, no `content-length` on compressed bodies. Order, outermost
first, which is the order `.layer` calls are written last to first:

1. headers and caching policy (`SetResponseHeaderLayer`), tracing, limits;
2. `compression()`, so it sees every answer, files from `ServeDir` included;
3. `validators()`, for the routes you added outside `src/app`;
4. `exported::serve`, when used (it answers from files and passes the rest on);
5. the router: `app::router(&state)` and your routes.

When a folder is served at the root with the pages as the fallback, turn off the redirect
`ServeDir` makes for a folder without a trailing slash, or `/docs` becomes `/docs/` before a
page can answer:

```rust
let files = ServeDir::new("static").redirect_to_trailing_slash(false).fallback(pages);
```

If a duplicate of tower-http shows up in `cargo tree -d` (a different major pulled by an HTTP
client such as reqwest), it is the client's own dependency and not the framework's: it only
matters if you pass types between them.

## A page as bytes at startup

For a rate limiter or static-file fallback, use `sorta_next::fetch_html` to render a
template once through the router in-process. It sends a GET with `Accept: text/html`
and `Accept-Encoding: identity`. Pass the status the template route actually answers:
`200 OK` for a template route or the actual `404` or `429`. The result is `Bytes`, or
a path-specific error for an unexpected status, wrong media type, encoding or empty body.
The app assigns the outward status and headers.

Render them after `with_state`, and hand the bytes to the layer that sends them, as that
layer's own state. A page can come with its headers: `sorta_next::fetch_request(&pages,
request)` sends any `Request<Body>` (an `Accept-Language`, a cookie) and returns the same
`Fetched`, whose `headers` you can use to build the answer. `fetch(&pages, path)` sends a
GET without headers. The rendered bytes belong to the serving layer's state because the
pages need `AppState` before rendering.

```rust
// main.rs. src/app/too-many-requests/page.rs is a page like any other; it may read the state.
async fn site(state: AppState) -> Result<axum::Router, String> {
    let pages = app::router(&state).with_state(state.clone());
    let too_many = sorta_next::fetch_html(&pages, "/too-many-requests", StatusCode::TOO_MANY_REQUESTS).await?;
    Ok(pages
        .merge(api::router().with_state(state))
        .layer(axum::middleware::from_fn_with_state(too_many, rate_limit)))
}

async fn rate_limit(State(page): State<Bytes>, request: Request, next: Next) -> Response { ... }
```

`site()` becomes `async`, and so does `router()`; tests call `crate::router().await`.
`crates/sorta-next/tests/startup_pages.rs` is the recipe as a test.

- A handler outside `src/app` that answers with the 404 page should be a `page.rs` returning
  `crate::app::not_found().await` (see "A page that may not exist"), not hold the bytes.
- Fetch through the router with state applied. To use an exported template, fetch through
  the router that serves the export. The identity request selects uncompressed HTML.
- The page keeps its route: `GET /too-many-requests` answers what a refused visitor sees,
  with its own status (429, so nothing indexes it). There is no unrouted kind of page, on
  purpose: every page is tested with `get(&router, path)` the same way, and hiding one
  would need a second way to render. If a path really must not answer, refuse it in front
  of the router, after the fetch (a `.layer` in `main.rs` that answers that path with the
  404 bytes).

For a static build, `Routes::new(app::FIXED_PATHS).not_found("/404")` writes a
`404.html` artifact from a source that answers HTML with status 404. The exporter
validates it before replacing the last export. The artifact stays out of the exported
URL index and the sitemap. Point the app's static fallback at the file and keep its
HTTP 404 status and error cache policy. The source 404 may set `Cache-Control: no-store`.
Ordinary `Routes::file` still requires 200.

If the same HTML is also a public 200 page, declare that page in the export and use
`Routes::not_found_from_page("/missing-template", "/404.html")`. The exporter checks
the 404 template against the planned page before writing. `Dir::original_file("/404.html")`
gives the indexed artifact path to an app's fallback. The ordinary page export supplies
the identity file and the Brotli and gzip copies where smaller.

## Tests

A site's tests live in `src/tests.rs`, declared in `main.rs` as `#[cfg(test)] mod tests;`.
A test of one page's (or layout's) own functions may sit at the bottom of its `page.rs` or
`layout.rs`, in `#[cfg(test)] mod tests { use super::*; ... }`, and can call
`crate::router()` like any test. Only the file's top-level `pub async fn`s are handlers, so
a test named `post`, or a string that says `pub async fn post`, adds no route. Snapshot
tests stay in `src/tests.rs`: insta writes `snapshots/` beside the test's file, and under
`src/app` that folder would sit in the route tree and rebuild the router on every update.
`examples/notes/src/app/new/page.rs` has the example.
`main.rs` builds the whole site in `fn router() -> axum::Router` (state applied), and
`main` only serves it, so tests get exactly what the server does. The site turns on the
helpers in `[dev-dependencies]` only:

```toml
[dev-dependencies]
sorta-next = { workspace = true, features = ["testing"] }
insta = "1"
```

```rust
use sorta_next::testing::{check_links, get, internal_links, post_form, pretty, send};

#[tokio::test]
async fn privacy() {
    let page = get(&crate::router(), "/privacy").await;   // in-process: no port, no server
    assert_eq!(page.status, axum::http::StatusCode::OK);
    insta::assert_snapshot!("privacy", pretty(&page.text()));
}
```

| Helper | |
|---|---|
| `get(&router, path)` | Sends a GET through the router (as `sorta_next::fetch`). Returns `Fetched { status, headers, extensions, body }` (the body is `Bytes`; `.text()` is the string). Redirects are not followed: check `status` and `headers["location"]`. |
| `post_form(&router, path, &[("title", "Hi")])` | Posts the fields as an HTML form would. |
| `send(&router, request)` | Any `axum::http::Request<axum::body::Body>`: a cookie, a header, JSON. `Request::get("/admin").header("cookie", "admin=1").body(Body::empty()).unwrap()` |
| `pretty(html)` | The HTML with one tag per line, for readable snapshot diffs. Changes nothing else. |
| `internal_links(html)` | Every `href`, `src` and `srcset` URL starting with `/`, deduplicated, in order. |
| `check_links(&router, pages, exceptions)` | Requests every `internal_links` URL on the listed pages. See below. |
| `check_exports(&served, paths, Some(&rendered)).await.unwrap()` | Checks exported responses through the assembled router. Also requires the `export` feature. |
| `check_assets(&router, scripts::ASSETS).await.unwrap()` | Checks that every embedded asset is served through the assembled router. |
| `check_script_imports(scripts::ASSETS).unwrap()` | Parses the embedded ES modules with Node.js and checks local static imports and re-exports. |

`get`, `post_form` and `send` panic when the answer is a `Page` that did not come through
`app::router(&state)` (a `Page` from a route in `main.rs`, which a browser would get without its
layout), naming the method and path. Pages from a site with no `layout.rs` at all are fine:
the check is that the page went through the generated router, not that a layout exists.

- **Exports.** Use the same required paths as the build. Each GET must return 200 with
  the `Exported` marker. The check rejects empty HTML, a rendering fallback, a static
  route hiding the export, or a Brotli or gzip response that decodes to different bytes.
  The server may return the original when an encoding is unavailable. Pass a second router
  without file serving to compare repeatable bodies and content types, or `None` to omit
  that comparison. Use offline fixtures since fallback handlers can run.
- **Embedded assets.** Pass the assembled router and one complete build table per call,
  such as `scripts::ASSETS` or `styles::ASSETS`. Each GET requests identity encoding and
  must return 200 with the declared content type and exact embedded bytes. Failures are
  listed by path. This helper needs only `testing`. Keep import and page-specific checks
  alongside it, and use offline fixtures since fallback handlers can run.
- **Scripts.** Only tests that call `check_script_imports` need `node` on PATH with
  `--experimental-vm-modules` (tested on Node 22). No npm install. It resolves `./`, `../`
  and root-relative imports against the generated URLs, including side-effect imports
  such as `import "./init.js"`. It never executes a module or fetches a URL. Check
  dynamic `import()`, bare names and external URLs separately.
- **Links.** `check_links` returns a `LinkReport`; assert it with the report as the message:

  ```rust
  let report = check_links(&crate::router(), &["/", "/privacy"], &["/terms-of-use"]).await;
  assert!(report.is_ok(), "{report}");
  assert!(report.checked > 5);
  ```

  Each listed page must answer 2xx, and so must each link on it, directly or through at most
  5 redirects. Fragments are dropped, and linked pages are not crawled. A failure names the
  target and the pages that link to it. The third argument lists targets known to be broken;
  one that now resolves or is no longer linked fails the test, so delete it. The helper skips
  relative links and fragment-only links. It follows root-relative redirects even when a
  query parameter contains another URL. It accepts absolute URLs (including the site's own
  origin) and `//host` redirects without requesting them. A path-relative `Location` fails.
  Use a fixture router whose GETs write nothing and call no live service.
- Snapshots are in `src/snapshots/`. After an intended change, accept the new ones with
  `INSTA_UPDATE=always cargo test` (or `cargo insta accept`, if installed), then read the diff.
- The component macro's and `rsx!`'s compile errors are tested with `trybuild` in
  `crates/sorta-next/tests/ui/` (driver `tests/ui/main.rs`). After a compiler upgrade or an intended change to a message,
  regenerate the `.stderr` files with `TRYBUILD=overwrite cargo test -p sorta-next --test ui`.
  The toolchain is pinned in `rust-toolchain.toml` because those files depend on it; on any
  other compiler the test says so and passes without comparing.

## Styles

A site has one stylesheet, compiled by Tailwind 4's standalone binary from `build.rs`. No
Node. A site with plain CSS and no Tailwind calls
`sorta_next_build::stylesheet(&["styles/global.css", "styles/forms.css"])` instead: the files
are joined in order, as written, and everything below about `styles::CSS` and `HREF` is
the same. Either way there is one stylesheet per site, and no per-component scoped styles:
give a component's rules their own class names.

- `just setup` (once per machine; macOS or Linux, arm64 or x64) fetches the pinned Tailwind
  release into `tools/tailwindcss` and checks its SHA-256. The build uses the nearest
  `tools/tailwindcss` in the site crate's folder or any folder above it, so a repository
  can keep one at its root for a site crate that is not under the workspace root. To use
  another binary, set `TAILWINDCSS_BIN`; failing both, `tailwindcss` on `PATH` is used.
- `build.rs`:

  ```rust
  fn main() {
      sorta_next_build::generate();
      sorta_next_build::tailwind("styles/app.css");   // minified in release builds
  }
  ```

- `main.rs` includes the result and serves it with one line. `HREF` contains a hash of
  the CSS, so it is cached forever; brotli (quality 11) and gzip (level 9) copies are made
  at build time and chosen by `Accept-Encoding`, as for scripts:

  ```rust
  mod styles {
      include!(concat!(env!("OUT_DIR"), "/styles.rs"));   // CSS, HREF and ASSETS
  }

  // in router(): .merge(sorta_next::assets::routes(styles::ASSETS))
  ```

- The root layout links it: `<link rel="stylesheet" href=(crate::styles::HREF)>`. Pages do
  not add stylesheets of their own.
- `styles/app.css` holds `@import "tailwindcss";`, the `@source` lines, the
  theme (brand colours and fonts in `@theme`), and the site's plain CSS rules.
- Tailwind scans `src/` (and whatever `@source` adds) for class names as text. It sees
  only complete class names written as plain strings: `class="text-primary"` or a
  `const CARD: &str = "rounded-lg ..."` works, but `class={ "text-" (colour) }` does not
  generate a rule. Choose between whole names instead:
  `class=(if active { "text-primary" } else { "text-text" })`.

### Local fonts

Use `tailwind_with_fonts` or `stylesheet_with_fonts` to declare local faces in `build.rs`.
Each face becomes one `@font-face` rule in the final hashed, precompressed stylesheet.

```rust
use sorta_next_build::fonts::{Display, Face, Format, Source, Style, Weight};

fn main() {
    sorta_next_build::tailwind_with_fonts("styles/app.css", &[Face {
        family: "Example Variable",
        sources: &[Source::new("/fonts/example-latin.woff2", Format::Woff2)],
        weight: Weight::Range(100, 900),
        style: Style::Normal,
        display: Display::Swap,
        unicode_range: Some("U+0000-00FF"),
        preload: true,
    }]);
}
```

Keep serving the fonts at their existing URLs. `Source::new("/fonts/example-latin.woff2", …)`
uses `static/fonts/example-latin.woff2` under the crate. For a custom serving layout, add
`.with_file("assets/example-latin.woff2")` with the crate-relative file path.
Use literal root-relative URLs with ASCII letters, digits, hyphens, underscores, periods,
or tildes in each segment. The build checks the resolved files and their WOFF or WOFF2
signatures, and Cargo watches them for changes. Use a separate face per subset or weight
and list fallback formats in CSS preference order when needed.

Put `(crate::styles::FONT_PRELOADS)` in the root layout's head where the links belong.
Only faces with `preload: true` request one. The first source supplies the URL and
MIME type, with `crossorigin` for anonymous font loading. Shared URLs emit one link.
The helpers generate into `OUT_DIR` and leave font hosting to the app.

If another tool owns the stylesheet build, call
`sorta_next_build::fonts::generate(root, &faces)` after resolving the fonts' public URLs.
Give the CSS from `generated.css()` to that asset pipeline and place
`generated.preloads()` in the document head. Use `generated.files()` to track
the font inputs. The generator validates the sources and leaves bundling and file
watching to the caller.

## Adding sorta-next to a project

A site depends on two crates from crates.io, as in "Starting a site": `sorta-next` and,
in `[build-dependencies]`, `sorta-next-build`. They work in any Cargo workspace, or none;
no `[patch]`, no vendored crates, no workspace settings.

- **Rust 1.88 or later** (edition 2024 and `let` chains). `just msrv` checks it.
- **tower-http 0.7.** sorta-next uses tower-http 0.7 and brotli 9 (the version tower-http
  0.7's compression pulls in). A site on another tower-http major links two copies of
  both; check with `cargo tree -d -e normal -p <site>`. (`examples/calendar/tests/dependencies.rs`
  checks it against the lockfile.)
- **Tailwind** is needed only for `sorta_next_build::tailwind`: `TAILWINDCSS_BIN`, a
  `tools/tailwindcss` in the site crate's folder or one above it (the repository root, say;
  copy the `setup` recipe from this repository's justfile), or `tailwindcss` on `PATH`. Plain CSS
  (`sorta_next_build::stylesheet`) needs nothing.

### From a local checkout

Before a release is on crates.io, or to try a change to the framework, depend on a checkout
of this repository by path instead (paths relative to the site's `Cargo.toml`):

```toml
[dependencies]
sorta-next = { path = "../sorta-next/crates/sorta-next", features = ["export"] }

[dev-dependencies]
sorta-next = { path = "../sorta-next/crates/sorta-next", features = ["testing"] }

[build-dependencies]
sorta-next-build = { path = "../sorta-next/crates/sorta-next-build" }
```

Cargo finds `sorta-next-rsx` and `sorta-next-macros` through those. `just acceptance` builds
exactly such a site, outside this workspace, on every `just check`.

### From the git repository

A site built where the checkout is not (a Docker build, CI) can name the repository,
<https://github.com/christopher-caldwell/sorta-next>, pinned to a commit, the same way in
each section above:

```toml
sorta-next = { git = "https://github.com/christopher-caldwell/sorta-next", rev = "<commit>", features = ["export"] }
sorta-next-build = { git = "https://github.com/christopher-caldwell/sorta-next", rev = "<commit>" }
```

The repository is private for now, so the build needs read access to it (for Cargo, a
token or SSH key with `net.git-fetch-with-cli = true`).

## The rsx fork and hypertext

`rsx!` and `rsx_borrow!` come from `crates/sorta-next-rsx`, a fork of `hypertext-macros`
0.12.1: components built through a checked builder; errors for unclosed tags, `{...}`,
`[...]` on a prop and inline script; and generated paths through
`::sorta_next::__private::hypertext`, so sites need no `hypertext` dependency. Only
`rsx!`, `rsx_borrow!` and the `Renderable` derive are exported; upstream's `maud!`,
`attribute!` and `*_static!` are gone. `crates/sorta-next-rsx/hypertext-macros-0.12.1.patch`
is the whole difference from upstream. The runtime is the unmodified `hypertext` crate,
pinned to `=0.12.1` in `crates/sorta-next/Cargo.toml` (the generated code calls its
macro-facing items). A site meets hypertext only through the prelude: `Renderable` (a
component returns `impl Renderable`), `Raw`, `Rendered`, the attribute traits (to declare a
custom attribute) and `sorta_next::Attribute`. The crate itself is not re-exported, so a
hypertext bump changes that list only if one of these items does.

- After editing `crates/sorta-next-rsx/src`, run `just rsx-diff` to rewrite the patch file.
- To move to a new hypertext release: `just rsx-refork <version>` rebuilds the fork's
  `src` from that release plus the patch (a hunk that no longer applies is named); then set
  `hypertext = "=<version>"`, rename the patch file with `just rsx-diff <version>`, and run
  `just check`. The fork's version and sorta-next's go up together.

## Compression measurements

The encoder's working memory grows with the quality, and it is allocated per
concurrent response. Two measurements:

| | Fastest (0) | Quality 4 |
|---|---|---|
| A real site, 10 to 17 KB pages: resident memory after 300 requests at 30 at once | about 24 MiB | about 97 MiB |

And the calendar example (small pages, macOS, a 50-request burst; brotli with tower-http's
fixed 22-bit window), which understates the cost of larger pages:

| Quality | `/` bytes | Peak extra memory, 50 at once |
|---|---|---|
| 0 (fastest, the default) | 4911 | 9 MB |
| 4 | 4097 | 16 MB |
| 5 | 3785 | 24 MB |
| 6 | 3769 | 38 MB |
| 11 | 3417 | 30 MB |

Quality 4 is about 17% smaller than 0 on those small pages. Qualities 2 and 3 are the
worst for memory (the window is fixed at 22 bits), so avoid them. Quality 11 is for files
compressed once, as export and the assets do. Behind Cloudflare the origin's quality does
not decide what a visitor downloads: it recompresses HTML itself (a page that left the
origin as 3,424 bytes of brotli arrived as 4,120). Linux memory was not measured.
