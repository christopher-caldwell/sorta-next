# Porting an existing site to sorta-next

Advice for moving an Astro or Next site onto sorta-next, from porting a 23-page Astro site.
Nothing here is a framework feature: sorta-next has none for migration. Everything the port
uses is the ordinary API in [CONVENTIONS.md](CONVENTIONS.md); read that first.

## From the copied `pages` crates

A site that copied the early `pages` crates into its own repository (a local `pages` and
`pages-macros`, a `[patch]` for hypertext) drops them: depend on `sorta-next` and
`sorta-next-build` as in CONVENTIONS, delete the copies and the `[patch]`, and change
`use pages::...` to `use sorta_next::prelude::*`. What the copies had by hand now exists: the
validator layer is `sorta_next::validators()`, compression is `sorta_next::compression()`,
and a page rendered at startup is `sorta_next::fetch` / `fetch_request`. Then follow
"Upgrading from 0.0.1 to 0.0.2" below, which applies to any site on 0.0.1.

## Before you start

- **Keep the old build.** Build the old site once (`astro build`, `next build` with static
  export or a running server) and keep its output and its server outside the repository.
  Every check below compares against it.
- **Record the old headers.** For every path, record all response headers twice, with no
  `Accept-Encoding` and with `br`. A header diff is the check most likely to catch a
  mistake no other check sees.
- **Add the dependency** as in CONVENTIONS, "Adding sorta-next to a project": two crates
  from crates.io, or by path from a local checkout before a release.

## Order of work

1. **The shell.** The root `layout.rs` (document, header, footer) and `not_found.rs`. Get
   one page rendering inside it before porting more.
2. **Shared components**, as `#[component]` functions.
3. **The pages**, one `page.rs` per old route. Prose-heavy pages port fastest by converting
   the old build's rendered `<main>` to rsx with a throwaway script (an HTML parser that
   writes quoted text and attributes as written), then replacing the dynamic parts with
   components.
4. **Styles** (below), then **scripts** (below).
5. **Routes that are not pages** (`robots.txt`, a sitemap, feeds, file downloads) as plain
   axum routes in `main.rs`, except anything that can answer with the 404 page: that is a
   `page.rs` returning `Response` (CONVENTIONS, "A page that may not exist").
6. **Decide which pages are static.** A page that reads nothing from the request, state or
   clock gets `.prerender()`; everything else stays dynamic, which is the default.

## Where the old framework's ideas go

| In the old site | In sorta-next |
|---|---|
| A page's frontmatter or props passed to a layout (`documentTitle`, an Open Graph image) | `Page::with(value)` and `meta.get::<T>()` in the layout |
| A layout that needs site configuration | A `static` set in `main` (CONVENTIONS, "Data for layouts") |
| `Astro.response.status = 404`, `notFound()` | `crate::app::not_found().await`, from a `page.rs` |
| `<Component as="section">` | An enum prop and `@match`, markup once per arm |
| `{items.filter(...).map(...)}` in markup | Collect into a `Vec` first, then `@for x in &vec` |
| Scripts bundled per component | One ES module per component in `scripts/`, rendered by the component as `<script type="module" src=(crate::scripts::NAME)>` |
| A build-time year in the footer | Computed in the layout per request, or a constant |
| Layout data every page must pass (the asset tags for its kind of page) | `.with(value)` on each page, read with `meta.require::<T>()`, so a page that forgets it fails its tests |
| A validator middleware (weak `ETag`, 304) around the rendered pages | Delete it for routes under `src/app`: `app::router(&state)` gives every 200 GET answer one, after the layouts. For routes you add yourself (`robots.txt`, a sitemap, a `ServeDir`), `.layer(sorta_next::validators())` gives them the same |
| `not_kept(response)` / a header set on the `Response` | `.header(header::CACHE_CONTROL, "private, no-store")` on the `Page` |
| A route layer on one page or section (`.route(...).layer(...)`) | A `middleware.rs` in that page's folder (CONVENTIONS, "Guards"); an auth check stays an extractor |
| A page rendered to a string at startup (a 429 or a fallback 404), kept in the app state | A `page.rs` for it, fetched once with `sorta_next::fetch(&router, path)` after `with_state`; the bytes become the limiter's or fallback's own state, not a field of the app state (CONVENTIONS, "A page as bytes at startup") |
| Template whitespace between inline elements (`</button>` newline `<a>`) | An explicit `" "` node, not `&nbsp;` (which stops wrapping): `rsx!` keeps none (CONVENTIONS, "rsx syntax") |
| Inline `<script>` or `onclick` | Not compiled: a module in `scripts/` |

## Styles: from scoped blocks to one stylesheet

sorta-next has one stylesheet per site and no scoped styles. Converting scoped `<style>` blocks
was the largest single cost of the port. What worked:

- **Give every component and page root a class of its own**, if it has none, and prefix
  each of its rules with it: Astro's `h3 { ... }` in `Footer.astro` becomes `.footer h3`.
  `:global(x)` becomes plain `x`. A script can do the rewriting; check its output by hand.
- **Know the two ways the result differs from scoping:**
  - *Specificity.* Astro adds its attribute to every compound of a selector; a class prefix
    adds one class. A rule like `.burger[aria-expanded] .lines` can end up one class
    weaker than before, and lose to a rule it used to beat.
  - *Leaks into children.* `.page .stack` also matches a `.stack` inside a child
    component, which Astro's scoping never did. Look for every class name used by more
    than one component, and check each.
- **Keep the order** the old build's CSS had (global, then shared, then components, then
  pages) in `sorta_next_build::stylesheet(&[...])` or the `@import` order of `styles/app.css`.
- **Don't miss a block.** A page's own scoped style (the 404's, typically) is easy to
  overlook and invisible to markup checks. Count the old build's `<style>` blocks and tick
  them off.

### A site written for Tailwind 3

The standalone binary is Tailwind 4. Markup written for Tailwind 3 mostly works, but these
differences showed up in a computed-style comparison of a real port, and each needs a rule
in `styles/app.css` or a renamed class:

- `hover:` applies only on devices that can hover: `@custom-variant hover (&:hover);`.
- Buttons lost the pointer cursor; borders default to the current color, not gray-200;
  placeholders to the text color at half strength, not gray-400. Restore each in
  `@layer base` if the design relied on it.
- Renamed: Tailwind 3's `rounded-sm` is `rounded-xs`, `rounded` is `rounded-sm`,
  `shadow-sm` is `shadow-xs`, `outline-none` is `outline-hidden`, `ring` is `ring-3`.
- `space-y-*` puts the gap below every child but the last, where Tailwind 3 put it above
  every shown child but the first and skipped children with the `hidden` attribute. A list
  whose last item a script hides gets an extra gap. Define Tailwind 3's version under
  another name (`@utility stack-y-* { & > :not([hidden]) ~ :not([hidden]) { margin-top:
  calc(var(--spacing) * --value(integer)); margin-bottom: 0; } }`) or use `flex flex-col
  gap-*`.
- Colors with an opacity (`text-text/70`) compute to `oklab(...)` instead of `rgba(...)`,
  and `rounded-full` to a huge length instead of `9999px`: the same on screen. Normalise
  both before comparing computed styles.
- Buttons inherit the font (`font: inherit`), so a parent's `tabular-nums` now reaches
  buttons inside it, which Tailwind 3's reset dropped. Usually what the markup meant.

## Scripts: TypeScript to plain ES modules

sorta-next has no bundler. Put each entry point in `scripts/` as a plain `.js` ES module,
or keep the old bundler and hand its manifest's tags to the layout (CONVENTIONS, "A bundler
instead"). The rest of this section is for the first way.

- Strip the types by hand, or compile once with `tsc --target es2022 --module es2022` and
  keep the output as the new source. JSDoc comments (`/** @param {HTMLElement} root */`)
  keep editor checking without a build step.
- Imports between modules are relative URLs with the `.js` extension
  (`import { x } from "./lib/util.js"`). Bare package imports do not resolve in a browser:
  copy the few functions you need, or vendor the package's ES module file into `scripts/`.
- Tests written for vitest usually run under Node's own runner (`node --test`) with small
  changes; name them `*.test.js` so they are not served.

## Proving parity

Run every check against the old build and the new server side by side.

1. **Markup.** Dump every page (a test that writes `get(&router(), path).text()` to files) and
   diff against the old build's HTML after normalising what is expected to differ:
   framework attributes (`data-astro-cid-*`), asset URLs, entity spelling (`&#39;` vs
   `'`), whitespace at text edges, and the scope classes you added. The rest should be
   identical.

   Compare the DOM too, and there **treat whitespace between elements as significant when
   either neighbour is inline** (`a`, `button`, `label`, `input`, `select`, `span`, `img`,
   ...): the old templates' newlines between `</button>` and `<a>`, or between a `<label>`
   and its `<input>`, drew a space, and `rsx!` writes none unless you add `" "`. A
   comparison that collapses all inter-element whitespace passes while the page has lost
   those spaces; this check is the only one that catches them (a screenshot often does
   not, inside flex or grid where the space draws nothing anyway).
2. **Computed styles.** In a headless browser, load each page from both servers at a phone
   and a desktop width and compare every element's computed style and box. This is the
   only check that finds a missed or leaking style rule. Ignore custom properties' spelling
   (`.5rem` vs `0.5rem`).
3. **Headers.** Diff every response header per path, with and without `br`: status,
   `content-type`, `cache-control`, security headers, `vary`, redirects. A 404 that is
   suddenly smaller, or no longer compressed, is the sign of a page rendered without its
   layout.
4. **Behaviour.** Re-run the old site's accessibility and interaction checks (tab order,
   dialogs, form errors) against the new server.

## What will differ, and is fine

- **Dynamic pages are compressed per request**, at the fastest level (`compression_level` picks another), with
  `transfer-encoding: chunked` and no `content-length`, where the old build served
  precompressed files. Pages marked `.prerender()` and exported are served from
  precompressed files again.
- **Rendered pages have a weak `ETag` and no `Last-Modified`** (none at all on a
  `no-store` page); exported pages have a strong `ETag` per encoding and `Last-Modified`.
- **Small text routes** (`robots.txt`, a sitemap) may fall under the compression threshold
  where the old build shipped `.br` copies.
- **Asset URLs change**: one hashed stylesheet, and scripts under `/scripts.<hash>/`.
  Purge any CDN after the cut-over.
- **Empty attributes** are written `value=""` where the old build may have written `value`:
  the same to a browser.

## Upgrading from 0.0.1 to 0.0.2

Every breaking change, in the order you will meet them. Each can be applied by search and
replace plus `cargo check -p <site>`; the compiler names what is left.

1. **Versions.** `sorta-next = "0.0.2"`, `sorta-next-build = "0.0.2"` (and in `[dev-dependencies]`),
   in whichever manifest names them (the workspace root or a member crate). Then
   `cargo update -p sorta-next -p sorta-next-build`; the macro and rsx crates follow.
   Remove any `hypertext`, `sorta-next-rsx` or `[patch]` entry; a site never needed them.
2. **`app::router()` takes the state.**
   ```rust
   // before
   app::router().merge(...).with_state(AppState {})
   // after
   let state = AppState {};
   app::router(&state).merge(...).with_state(state)
   ```
   A site that builds the router in several places (tests, `site()`) changes each call.
   The state exists before the call and is `Clone`, as `with_state` already required.
3. **`middleware.rs` takes the state.**
   ```rust
   // before
   pub fn middleware(router: Router<AppState>) -> Router<AppState> { ... }
   // after
   pub fn middleware(router: Router<AppState>, _state: &AppState) -> Router<AppState> { ... }
   ```
   (name it `state` and use `from_fn_with_state(state.clone(), f)` if a layer needs it).
   A layer that answers with a page this same router renders at startup (a rate limiter's
   or a fallback's copy of a page) stays outside `app::router`: as folder middleware it
   would also catch the startup fetch.
4. **Layouts take `&Markup` and return `impl Renderable`.**
   ```rust
   // before
   pub fn layout(meta: &Meta, children: &str) -> String {
       rsx! { <head>(Raw::dangerously_create(&meta.head))</head>
              <main>(Raw::dangerously_create(children))</main> }.render().into_inner()
   }
   // after
   pub fn layout(meta: &Meta, children: &Markup) -> impl Renderable {
       rsx! { <head>(&meta.head)</head> <main>(children)</main> }
   }
   ```
   Use `rsx!`, not `rsx_borrow!`: `rsx!` takes ownership of the layout's `let` bindings
   (a title, a canonical URL), and `&Meta` and `&Markup` are `Copy`, so it compiles as
   written. `rsx_borrow!` fails with "closure may outlive the current function" (E0373)
   once the layout has a `let` binding or hands `children` to a helper. Do not name lifetimes on the layout.
   A helper the layout calls changes the same way: it takes `children: &Markup`, takes any
   head as `impl Renderable` by value (a `&impl Renderable` of a temporary fails with E0700),
   returns `impl Renderable` and builds with `rsx!`.
   A nested layout that returned `Layout` keeps returning it: `Layout::new(rsx! { ... })`.
   `meta.head` is a `Markup`, no longer a `String`; format it with `(&meta.head)`. Code
   that built a `String` from `children` (`format!("<div>{children}</div>")`) becomes an
   `rsx!` block. `Markup` has `is_empty()` and nothing else: there is no way to get
   a `&str` out, on purpose.
5. **Text given as markup is escaped now.** `Page::new`, `Page::head` and `Layout::new` take
   `impl Renderable`, not `impl IntoHtml`, and a `String` is text.
   ```rust
   // before
   Page::new("Post", html_string)                 // markup, unescaped
   Page::new("Hi", body().render())               // the .render() was needed for impl Renderable
   // after
   Page::new("Post", Raw::dangerously_create(html_string))   // trusted markup, said so
   Page::new("Hi", body())                                    // no .render()
   ```
   Search for `Page::new(`, `.head(` and `Layout::new(` whose argument is a `String`, `&str`
   or `format!`. Pages that already passed `rsx!` blocks change nothing. `IntoHtml` is gone from
   the prelude.
6. **`maud!` and friends are gone.** `maud!`, `maud_borrow!`, `*_static!`, `attribute!` and
   upstream's `#[component]` are removed; only `rsx!` and `rsx_borrow!` exist. Rewrite a
   `maud!` block as `rsx!` (CONVENTIONS, "rsx syntax").
7. **`sorta_next::hypertext` is gone.** `sorta_next::hypertext::validation::Attribute` is
   `sorta_next::Attribute`. Everything else a site used is in `sorta_next::prelude::*`.
8. **`Fetched` and `testing::Rendered` are one type.** `get`, `post_form`, `send` and
   `fetch` return `Fetched { status, headers, extensions, body: Bytes }`.
   ```rust
   // before                      // after
   page.body                      page.text()          // a String
   fetch(&r, p).await.body        fetch(&r, p).await.text()   // or keep the Bytes
   ```
9. **`exported` shrank.** Only `serve`, `Dir` and `Exported` remain. Delete uses of `Index`,
   `Entry`, `key`, `page_dir`, `serve_index` and `MARKER_FILE`. `export::Report`, `Written`,
   `Skipped` and `Error` are `#[non_exhaustive]`: matching on one needs a `_` arm, and
   `Written { html, br, gz }` is `Written { path, file, bytes, br: Option<usize>, gz: Option<usize> }`.
   `export(router, app::FIXED_PATHS, dir)` is unchanged.
   - A check for "is this directory an export" (`MARKER_FILE`, a hand-written `is_export`)
     becomes `exported::Dir::open(dir)?`. Its error names the directory, so a startup
     check returns it as is; `Dir` says how many pages and files it serves, for a log line.
   - Other GET routes (`robots.txt`, a sitemap) are exported only when named:
     `export::Routes::new(app::FIXED_PATHS).file("/robots.txt")`. The old call keeps
     working and leaves them rendered per request. `Report::written` then holds pages and
     files together.
   - A route you add to `Routes` is rendered once, at export. One that reads the clock
     (a `security.txt` with an `Expires:` date) is fixed at build time and goes stale
     without a deploy.
   - Exported pages' ETags end `-id`, `-br` or `-gz` (the plain one ended `-html`), and
     exported files gain an `ETag` and `Last-Modified`. A test or CDN rule that pinned an
     old ETag changes.
10. **`Meta`, `assets::Asset`, `Fetched`, `Written` and `Skipped` are `#[non_exhaustive]`.**
    A site constructs none of them (a test that built a `Meta` by struct literal renders a
    page through the router instead, as `get` does). A struct pattern needs `..`.
11. **`with_layout` and the asset constructor moved to `__private`.** Generated code only;
    a site that called `sorta_next::with_layout` by hand calls nothing: use a `layout.rs`.
12. **`sorta_next_build::generate_from` is private.** Call `generate()` from `build.rs`.
13. **The validator covers every 200 GET/HEAD answer under `src/app`**, not only a `Page`
    (JSON and file answers get a weak `ETag` now), and no longer a POST's answer. Nothing to
    change unless a test asserted the absence of an `etag`, or recorded a 304's headers:
    the validator's 304 carries the `etag` and the response's other headers
    (`cache-control`, `vary`, whatever layers add) but no `content-type`.
14. **`compression()` is unchanged** (the fastest level). New: `compression_level(q)` for
    another quality, and one `compression()` over everything now handles a `ServeDir` of media,
    ranges and precompressed files, so a site that built its own `CompressionLayer` with a
    predicate for them can drop it.
15. **New: `validators()`** gives routes outside `src/app` (`robots.txt`, a sitemap,
    `security.txt`) the same weak `ETag` and 304, in place of a hand-made layer. Put it on
    a router of its own and merge that, so the pages are not wrapped twice.

## Upgrading from 0.0.2 to 0.0.3

Nothing that compiled on 0.0.2 stops compiling or behaves differently: change the versions
and `cargo update`, and the site is on 0.0.3. What follows is code a site can now delete.

1. **Versions.** `sorta-next = "0.0.3"`, `sorta-next-build = "0.0.3"` (and in
   `[dev-dependencies]`). Then `cargo update -p sorta-next -p sorta-next-build`.
2. **`robots.txt`, the sitemap and `security.txt` come from the framework.** If the site wrote
   them as routes (a `robots` handler, a sitemap handler, a `security` handler with an
   `Expires` date), replace them with the site's facts (CONVENTIONS, "Sitemaps, robots.txt and
   security.txt"):
   ```rust
   // before: three .route(...) lines, three handlers, a LISTED/UNLISTED table and its test
   // after
   let router = app::crawl(ORIGIN)
       .disallow("/api/")
       .exclude(["/thanks"])                    // only pages that are indexable but unwanted
       .security("security@example.com")
       .install(router.with_state(state));      // then .layer(validators()), compression()
   ```
   Delete the hand-written routes, the handlers, and the table-and-test that tied a sitemap
   to `FIXED_PATHS` (a page that calls `.noindex()` is left out by itself, and needs no `exclude`; one whose
   layout decides `noindex` must call it, or be named in `exclude`). Check the output against
   the old one; things that differ from a typical hand-written file: no `changefreq` or
   `priority` (nothing reads them), `security.txt` has no `Preferred-Languages` line and
   an `Expires` without milliseconds, and the sitemap is `application/xml`, one `<url>` per
   line. The first sitemap request renders every fixed page once, and answers `503` while
   one fails. An old sitemap address can stay as a route of its own with the same body, or
   redirect to `/sitemap.xml` (check the CDN has no redirect the other way).
   Keep a handler where the framework's file is not what the site serves: robots.txt with
   groups per crawler, a sitemap index under a legacy name. Keep it as it is, and add the
   others: a route of the site's own at one of the three paths wins, and `install` supplies
   the rest.
3. **Delete the export list.** `export::Routes::new(app::FIXED_PATHS).file("/robots.txt")
   .file("/sitemap.xml")` becomes `export(site(), app::FIXED_PATHS, dir)`. The export visits
   the three paths itself and writes `robots.txt` and the sitemap. `Routes::file` still works,
   and is still how a route that is not one of those three is exported (a feed, a legacy
   sitemap name); a hand-written route at one of the three paths can be written without
   naming it by marking its response with `Extension(sorta_next::Prerender)`.
4. **`security.txt` is not exported.** On 0.0.2 `.file("/.well-known/security.txt")` froze the
   `Expires` date at export time, and the file went stale a year after the last deploy. The
   framework's `security.txt` is rendered per request and the export skips it, so the date
   never lapses. Delete that `.file(...)` line along with the rest. The router answers it
   even with `SORTA_NEXT_EXPORT_DIR` set, as it does any path that was not exported.
5. **A sitemap with entries read per request** (listings from a database): `.sitemap_extra(...)`
   adds them after the pages. That sitemap is rendered per request and not exported;
   `robots.txt` still is.

## Upgrading from 0.0.3 to 0.0.4

Change the versions and `cargo update`. A site that compiled on 0.0.3 compiles on 0.0.4
unchanged: `Crawl::install` keeps its signature.

- **`install` no longer makes the router its fallback.** On 0.0.3 the result's fallback was
  the whole router, so merging it into a router and then setting that router's fallback (a
  `ServeDir`) answered every page `404`. On 0.0.4 `install` adds three routes to the router
  and returns it, so that order works. A site that worked around the 0.0.3 behaviour can
  simplify:
  ```rust
  // before: the crawl routes mounted one by one, over the pages as they were
  let crawl = app::crawl(ORIGIN).install(pages.clone());
  Router::new()
      .route("/sitemap.xml", any_service(crawl.clone()))
      .route("/.well-known/security.txt", any_service(crawl))
      .layer(validators()).merge(pages)
  // after
  app::crawl(ORIGIN).install(pages).layer(validators())
  ```
  (the old form keeps working). Put `validators()` after `install` and after anything that
  should be covered, as a layer wraps only what is in the router when it is called.
- **One behaviour change.** A `route_service` or `nest_service` (a `ServeFile`) at exactly
  `/robots.txt`, `/sitemap.xml` or `/.well-known/security.txt` used to win over the
  framework's file on 0.0.3. axum cannot put two routes at one path, so `install` now panics
  at startup, naming the path and saying what to do: serve that file with `get(handler)`
  (which still wins), or remove it. A `get` route or a file in a `ServeDir` fallback at those
  paths wins as before, except that a `get` route that answers `404` itself now wins too.

## Upgrading from 0.0.4 to 0.0.5

Set both `sorta-next` and `sorta-next-build` to `0.0.5`. Run
`cargo update -p sorta-next -p sorta-next-build` in the site workspace and commit
the lockfile. Rebuild the image including its export. No handler changes are required.

If export refuses a path, reserve the marker and page indexes for the framework and
keep files out of paths needed as directories. Use a fresh output directory if the
marker is invalid. Keep private or cookie-setting responses dynamic. Move shared
response headers such as `X-Robots-Tag` outside file serving.

## Upgrading from 0.0.5 to 0.0.6

Set both `sorta-next` and `sorta-next-build` to `0.0.6`, then run
`cargo update -p sorta-next -p sorta-next-build`. Commit the lockfile and rebuild
the site, including its export. No handler changes are required.

To count failed reads of indexed files, check the response extensions for
`sorta_next::exported::ExportReadFailed` before counting rendered pages. The
router still supplies the fallback. To check links through a local fixture router,
enable `testing` in dev-dependencies and use `sorta_next::testing::check_links`.

## Upgrading from 0.0.6 to 0.0.7

Set both `sorta-next` and `sorta-next-build` to `0.0.7`, then run
`cargo update -p sorta-next -p sorta-next-build`. Commit the lockfile and rebuild
the site, including its export. Existing routes need no changes.

To require specific exports, use the same URL list for `Routes::require_paths` at
build time and `Dir::require_paths` at startup. Leave dynamic routes out of the list.
For an offline test of the assembled router, use `testing::check_exports`.
Only the optional `testing::check_script_imports` check needs Node.js.
See CONVENTIONS.md for these checks and the standalone `Crawl::security_txt` response.

## Upgrading from 0.0.7 to 0.0.8

Update both `sorta-next` and `sorta-next-build` to `0.0.8`, including any test
dependency. Run `cargo update -p sorta-next -p sorta-next-build` and rebuild any
export with the new binary. Existing `generate()` calls continue to work.

Adopt the new helpers individually. See CONVENTIONS.md for generated route names,
metadata, scripts and sitemap paths. Remove matching raw tags when adopting the
renderers. Check public redirects before changing sitemap aliases. Keep an
independent list of required pages when generating navigation links.

## Upgrading from 0.0.8 to 0.0.9

Update both `sorta-next` and `sorta-next-build` to `0.0.9`, including any test
dependency. Run `cargo update -p sorta-next -p sorta-next-build` and rebuild any
export with the new binary. Existing font declarations need no changes.

Custom asset pipelines can call `sorta_next_build::fonts::generate` to obtain
validated CSS, preload markup, and input paths for their existing local font URLs.

## Upgrading from 0.0.9 to 0.0.10

Update both `sorta-next` and `sorta-next-build` to `0.0.10`, then rebuild any
export with the new binary. Existing metadata calls keep their output.

A layout that publishes paired directives can use
`metadata::Site::render_with_explicit_robots`. The page's `.noindex()` still
controls indexing and sitemap eligibility, and `Overrides::nofollow` still
controls whether crawlers should follow links.

## Upgrading from 0.0.10 to 0.0.11

Update `sorta-next` and `sorta-next-build` to `0.0.11`, then rebuild the export.

When the same branded error page has a direct public URL, register that page and the
rendered 404 template with `Routes::not_found_from_page`. Use `exported::Dir::original_file`
with the public URL to locate the shared file for the fallback service. The service
still sets the HTTP 404 status and cache policy for unknown paths.
