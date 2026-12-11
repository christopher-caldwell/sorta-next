# Roadmap

Known gaps and candidate work after 0.1.0, roughly in order. Nothing here is promised.

- **Validators and compression behind Cloudflare: unverified.** The weak `ETag`s on rendered
  pages, and brotli at quality 4, have been measured in-process and on macOS only. Cloudflare
  can rewrite or drop weak validators and recompresses on its own terms; neither has been
  checked behind it, nor under Linux/glibc memory behaviour.
- **Configurable generated paths.** Generated code names `::sorta_next` and
  `crate::AppState`. 0.1.0 makes a missing dependency fail with a message and documents the
  rest; renaming either would mean threading options through `generate()`, which no site
  has asked for. Left as is on purpose.
- **Build errors as values.** `generate()` panics, naming both files, on duplicate URLs and
  other layout mistakes; under `build.rs` that is the build error. `generate_from` is
  private now, so only the unit tests see the panic. Returning a `Result` would change
  nothing a site sees; left until a second front end (a CLI, an editor) needs it.
- **Component errors.** A missing prop or unexpected children name the tag through the
  fork's own messages, but the trait-bound text underneath still shows hypertext types
  (`Lazy<...>`). `#[diagnostic::on_unimplemented]` on the builder could trim it; it needs the
  trybuild expectations rewritten and has no effect on a site's code. Deferred.
- **Reducing hypertext further.** The prelude re-exports `Renderable`, `Raw`, `Rendered`, the
  attribute traits and `Attribute`. A component returns `impl Renderable`, and a custom
  attribute needs the traits, so wrapping them would only rename them. A hypertext bump
  stays a breaking release when those items change; the pin stays exact.
- **`just setup` on Windows.** The Tailwind fetcher knows macOS and Linux only;
  `TAILWINDCSS_BIN` works everywhere.
- **Following hypertext.** New hypertext releases are taken by re-forking the macros
  (`just rsx-refork`), never by widening the pin.
