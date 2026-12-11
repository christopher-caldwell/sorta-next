# Roadmap

Known gaps and candidate work after 0.0.1, roughly in order. Nothing here is promised.

- **API review before 0.1.** The names and signatures listed in the 0.0.1 review (see
  CHANGELOG) get settled, so 0.1 can be the first release with a stable surface.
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
