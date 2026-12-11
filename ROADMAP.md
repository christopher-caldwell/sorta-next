# Roadmap

Known gaps and candidate work after 0.0.1, roughly in order. Nothing here is promised.

- **API review before 0.1.** Settle these, found reading the 0.0.1 docs, so 0.1 can be the
  first release with a stable surface:
  - `with_layout` is public but only generated code calls it; it belongs in `__private`.
  - `exported` exposes its internals (`Index`, `Entry`, `key`, `page_dir`, `serve_index`,
    `MARKER_FILE`, `Exported`); sites use `serve`.
  - Public fields without `#[non_exhaustive]` on `Meta`, `assets::Asset`, `export::Report`,
    `Written`, `Skipped`, `Fetched`, `testing::Rendered`, and the `export::Error` enum:
    adding anything later is a breaking change.
  - `Fetched` and `testing::Rendered` are near-duplicates (`Bytes` vs `String` body).
  - `IntoHtml for String` takes any `String` as markup, unescaped; a name or a wrapper type
    that says so would make passing request data by mistake harder.
  - Layouts take `children: &str` and every layout writes `Raw::dangerously_create(children)`.
  - `sorta_next::hypertext` and the prelude's hypertext types make hypertext's version part
    of this API: a hypertext bump is a breaking sorta-next release.
  - Generated code assumes the dependency is named `sorta_next` and that the site defines
    `crate::AppState`.
  - `maud!` is exported beside `rsx!` but CONVENTIONS documents only `rsx!`; keep one.
  - `sorta-next-rsx` also exports upstream's `#[component]`, `attribute!` and `*_static!`,
    which nothing documents or uses.
  - `sorta_next_build::generate_from` is public only for tests, and returns a `String`.
- **`middleware.rs` with state.** It takes `Router<AppState>` but cannot yet build a layer
  that needs the state itself (`from_fn_with_state`); sites do that in `main.rs` today.
- **Build errors as values.** `sorta_next_build::generate_from` panics on duplicate URLs;
  returning a `Result` would make it testable without `should_panic`.
- **Component errors.** A missing prop or unexpected children could name the tag and the
  prop through `#[diagnostic::on_unimplemented]` instead of the builder's trait bounds.
- **Validators behind a CDN.** The weak `ETag`s on rendered pages have not been checked
  behind Cloudflare, which can rewrite or drop them when it compresses.
- **`just setup` on Windows.** The Tailwind fetcher knows macOS and Linux only;
  `TAILWINDCSS_BIN` works everywhere.
- **Following hypertext.** New hypertext releases are taken by re-forking the macros
  (`just rsx-refork`), never by widening the pin.
