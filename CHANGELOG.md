# Changelog

All crates in this repository (<https://github.com/christopher-caldwell/sorta-next>: `sorta-next`, `sorta-next-build`,
`sorta-next-macros`, `sorta-next-rsx`) share one version and are released together.

## 0.0.11 (2026-12-28)

- `Routes::not_found_from_page` validates a 404 template against a public exported page
  before writing. A static fallback can reuse that page and its compressed copies
  through `exported::Dir::original_file`.

## 0.0.10 (2026-12-28)

- `metadata::Site::render_with_explicit_robots` writes out both indexing and link-following
  directives, including `index, follow` for the defaults.

## 0.0.9 (2026-12-28)

- Custom asset pipelines can call `sorta_next_build::fonts::generate` to validate local
  font sources and get the CSS, preload markup and resolved input paths.

## 0.0.8 (2026-12-27)

- Opt-in `scripts::render` combines external scripts declared by pages and layouts,
  deduplicates identical declarations and reports conflicts before rendering.

- Opt-in `redirects::Table` validates one-hop exact redirects and resolves GET and HEAD
  with explicit status and query policies. Sites retain their HTTP serving policy.

- Opt-in `image::Image` renders escaped image markup from app-provided URLs, with
  a single typed list of density or width candidates.

- `tailwind_with_fonts` and `stylesheet_with_fonts` validate local font declarations and
  generate CSS and opt-in preload links for existing public font URLs. Font paths resolve
  under `static/` by default, with an explicit file override for custom hosting.
- `fetch_html` checks the expected status and identity HTML of an in-process request.
  `export::Routes::not_found` can write a validated `404.html` fallback artifact.
- Opt-in `sorta_next_build::generate_with_route_builders` generates fallible builders for
  selected single-parameter patterns. `route_params::collect_paths` sorts and validates
  concrete paths from app-supplied records.
- Opt-in `Crawl::sitemaps` serves a shared URL list at multiple paths, sitemap indexes,
  and permanent redirects. `robots_sitemap` chooses the advertised path.
- Opt-in `metadata::Site::render` combines root-layout defaults and typed page overrides
  for document, Open Graph and Twitter tags. The robots tag supports independent
  `noindex` and `nofollow` directives.
- Opt-in `sorta_next_build::generate_with_routes` exposes named constants for fixed page
  URLs and reports both source files when their names collide.
- `testing::check_assets` verifies an embedded asset table through the assembled router,
  checking status, content type, identity encoding and exact bytes.

## 0.0.7 (2026-12-26)

- `export::Routes::require_paths` checks the plan before clearing the previous export.
  `exported::Dir::require_paths` checks the packaged export at startup. Both report
  missing required URLs and zero-byte pages together.
- `testing::check_exports` checks that required URLs serve exported responses, compares
  compressed copies and optionally compares a separate rendering router.
- `testing::check_script_imports` uses Node.js only when called to check local static
  imports and re-exports against embedded scripts without executing them.
- `crawl::Crawl::security_txt` renders the security contact file independently of the
  other crawler routes. `security_languages` adds an optional `Preferred-Languages` line.

## 0.0.6 (2026-12-26)

- `sorta_next::testing::check_links` requests the internal links on the pages a test names, and
  reports broken targets with their sources, redirect loops and obsolete exceptions. It
  follows local redirects even when a query parameter contains an absolute URL.
- `sorta_next::exported::ExportReadFailed` is a response extension on the router's answer when
  an exported file could not be read. The fallback itself is unchanged.

## 0.0.5 (2026-12-15)

- Export checks reserved paths, compressed copies and file versus directory conflicts before
  clearing an existing export. Both the writer and reader verify the export marker.
- Export rejects responses with private or no-store cache policy, Set-Cookie or X-Robots-Tag
  instead of silently losing those directives. Apply shared headers outside file serving.
- Concurrent sitemap requests share the first successful scan. Failed scans remain retryable.
- Crawler HEAD responses retain the GET length and validator for stable content. Rendered
  responses and stored representations share weak ETag comparison.
- Layouts retain the updated request path and status in the response's `Meta`.
- Distinct URLs such as `/foo-bar` and `/foo_bar` generate distinct Rust names. A missing
  runtime dependency uses Rust's own diagnostic.

## 0.0.4 (2026-12-11)

Nothing that compiled on 0.0.3 stops compiling. MIGRATING.md, "Upgrading from 0.0.3 to 0.0.4".

- `Crawl::install(router)` adds `robots.txt`, the sitemap and `security.txt` to the router and
  returns it, with no fallback of its own. On 0.0.3 the whole router was the result's
  fallback, so a site that merged the result into a router and then set that router's
  fallback (a `ServeDir`) lost every page to a `404`. A route of the site's own at one of the
  three paths still wins (a `get` route, a file in a `ServeDir` fallback).
  **The one behaviour change:** a `route_service` or `nest_service` at exactly one of the
  three paths can no longer share the path with the framework's route, so `install` panics at
  startup saying to serve it with `get(handler)` or remove it. A site's own `get` route that
  answers `404` now wins instead of the framework's file.
- `install`'s routes answer with no `allow` header (an empty one appeared on a 200 and a 304 when the route was mounted with `any_service`). The tests compare the full header set of each file in both shapes.
- Tests mirror the two shapes real sites use `install` in (a `ServeDir` fallback with legacy
  sitemap routes, exported; `any_service` mounts beside the site's own `robots.txt`, merged
  under an outer `ServeDir` fallback).
- Documented: a layer such as `validators()` covers only what is in the router when `.layer`
  is called, so a route merged in afterwards (a site's own `robots.txt`) has no `ETag`; what
  the sitemap reads (`Page::noindex()` and `x-robots-tag` only); the first sitemap request
  renders every fixed page; keeping an old sitemap address; a test of the sitemap's URL set.
- The four crates are 0.0.4.

## 0.0.3 (2026-12-11)

Nothing that compiled on 0.0.2 changes behaviour. MIGRATING.md, "Upgrading from 0.0.2 to
0.0.3", lists what a site can delete.

- `sorta_next::crawl::Crawl`, and the generated `app::crawl(origin)`: `robots.txt`, a sitemap
  and `security.txt` supplied from the site's facts (`disallow`, `exclude`, `security`,
  `security_policy`, `sitemap_extra`). The sitemap lists the fixed pages that answer 200 and
  are not `noindex`. `install(router)` adds them in front of the router, and a route of the
  site's own at the same path wins.
- `export` visits `/robots.txt`, `/sitemap.xml` and `/.well-known/security.txt` without being
  told, and writes each whose response is marked `Prerender`. `Crawl`'s `robots.txt` and its
  sitemap (without `sitemap_extra`) are; `security.txt` is not, because its `Expires` reads the
  clock. A site's own route can mark itself with `Extension(Prerender)`.
  `Routes::file` is unchanged. A sitemap that cannot be built because a page failed makes the
  export fail naming it.
- `sorta-next` enables tokio's `sync` feature (finding the sitemap's pages once).
- The four crates are 0.0.3.

## 0.0.2 (2026-12-11)

Breaking changes are listed in MIGRATING.md, "Upgrading from 0.0.1 to 0.0.2".

- `sorta_next::validators()`: the weak `ETag` and `304` of pages as a layer for any routes
  (`robots.txt`, sitemaps, text routes). Same rules as pages, plus: GET and HEAD only, a body
  of known length up to 4 MiB. Every 200 answer of a route under `src/app` gets it now, not
  only a `Page`, and a POST's answer no longer does.
- `compression_level(quality)` picks a brotli quality (0 to 11) for `compression()`'s layer;
  `compression()` stays at tower-http's fastest level. One layer is now enough over the pages
  and a `ServeDir` in front of them: precompressed files, ranges, video, audio and fonts are
  left alone (tested). CONVENTIONS has the measurements and the rule.
- `fetch_request(router, request)`: `fetch` for a request with headers, so a startup page that
  negotiates on `Accept` answers as for a visitor.
- **Breaking:** `Fetched` and `sorta_next::testing`'s answer are one type, `Fetched` (the body
  is `Bytes`; `.text()` is the body as a `String`). `testing::Rendered` is gone: `get`,
  `post_form` and `send` return `Fetched`, with `extensions` too.
- Export beyond pages: `export::Routes::new(app::FIXED_PATHS).file("/robots.txt")` writes extra
  fixed GET routes (`robots.txt`, a sitemap, `security.txt`) to the export directory, and
  `exported::serve` answers them with the headers a page file gets (content type kept from
  the response, strong `ETag` per encoding, `Last-Modified`, brotli and gzip copies where
  they are smaller). `export(router, app::FIXED_PATHS, dir)` still works. The 404 stays rendered
  per request.
- `exported::Dir::open(dir)`: the export directory checked and read, as an `io::Result`, with
  `path()`, `paths()` and `len()` for a startup log line, then `.serve(router)`. A missing or
  foreign directory is an error, never an empty export.
- **Breaking:** `exported` exposes `serve`, `Dir` and the `Exported` response extension only:
  `Index`, `Entry`, `key`, `page_dir`, `serve_index` and `MARKER_FILE` are gone. `export::Report`,
  `Written`, `Skipped` and `Error` are `#[non_exhaustive]`; `Written { html, br, gz }` is
  `Written { path, file, bytes, br: Option, gz: Option }`, and `Error::Status` has a `file` field.
- `middleware.rs` can build a layer that needs the state: its function is now
  `middleware(router, state: &AppState)`, and the generated `app::router(state: &AppState)`
  hands the state down to it (`from_fn_with_state(state.clone(), ...)`). The site still applies
  the state with `.with_state`. **Breaking:** both signatures; every `app::router()` call and
  `middleware.rs` takes the new argument.
- **Breaking:** layouts take `children: &Markup` (a framework type for rendered markup) and
  return `impl Renderable` or `Layout`; `meta.head` is a `Markup`. `Page::new`, `Page::head`
  and `Layout::new` take `impl Renderable`, so a `String` is escaped text and trusted markup
  is `Raw::dangerously_create(html)`. `IntoHtml` is removed.
- **Breaking:** `sorta-next-rsx` exports `rsx!`, `rsx_borrow!` and the `Renderable` derive only.
  `maud!`, `maud_borrow!`, `*_static!`, `attribute!` and upstream's `#[component]` are gone.
- **Breaking:** `sorta_next::hypertext` is no longer re-exported. The prelude names the
  hypertext items a site uses, and `sorta_next::Attribute` covers custom attributes. A
  hypertext bump is a breaking release only if one of those items changes.
- `Meta`, `assets::Asset` and `Fetched` are `#[non_exhaustive]`. `with_layout` and the
  generated asset constructor moved to `__private`.
- `sorta_next_build::generate_from` is private. `build.rs` fails with a message naming the
  fix when `sorta-next` is missing from `Cargo.toml`; the generated routes say they need
  `AppState` at the crate root.

## 0.0.1 (2026-12-11)

First release. Every 0.0.x release may break the API, and cargo treats each 0.0.x as incompatible with the last, so a site moves up by editing its version on purpose.

- File routing: `page.rs`, `layout.rs`, `middleware.rs` and `not_found.rs` under
  `src/app`, with `[param]`, `[...rest]` and `(group)` folders, generated into an axum
  `Router` by `sorta_next_build::generate()`.
- `Page`, `Meta` and `Layout`: titles, descriptions, statuses, headers, `<head>` additions,
  typed data for layouts (`Page::with`, `Meta::get`/`require`), weak `ETag`s and `304`s for
  rendered pages.
- `rsx!` and `maud!` (from `sorta-next-rsx`, a fork of hypertext-macros 0.12.1) and
  `#[component]` with required, optional and defaulted props, checked at compile time,
  including refusing inline script for a strict CSP.
- Forms as plain handlers in `page.rs` (`post`, `put`, `patch`, `delete`).
- One stylesheet per site (Tailwind standalone or plain CSS) and plain `.js` client
  scripts, hashed into their URLs, embedded and precompressed at build time.
- `.prerender()` pages exported to files at build time (`export` feature) and served from
  them (`exported::serve`); fast compression for pages rendered per request.
- `testing` feature: in-process requests, form posts, pretty-printed HTML for snapshots,
  internal link checks.
- Example sites: `examples/notes` (dynamic) and `examples/calendar` (static).

Fixed while porting a real site (the CC Calendar booking pages) before release:

- `rsx!`: a self-closed element that is not void (`<path d="..." />`, `<div />`) compiles
  and is written with its closing tag (`<path d="..."></path>`), as CONVENTIONS already
  said. It was a type error.
- `sorta_next_build::tailwind` finds `tools/tailwindcss` in the crate's folder or any folder
  above it, nearest first, not only in the workspace root, so a site crate beside its
  workspace (`web/` next to `server/`) finds the repository's binary.
- CONVENTIONS: where `static/` comes from in a deployed binary, and what to do when
  `Page::new` refuses a body built by a function returning `impl Renderable`.
