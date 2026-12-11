# pages: file-routed HTML on axum

A small Rust framework: files under a site's `src/app` become routes, layouts wrap them,
and markup is written in `rsx!` with checked components. Everything else is plain axum. No
Node, no client framework.

**Read [CONVENTIONS.md](CONVENTIONS.md) before writing any site code.** It is short, and it
is the whole API. When the compiler rejects something, check its "When the compiler says"
table before reading framework source.

## Where things are

| Path | What |
|---|---|
| `examples/notes` | The example for server-side work: state, a form, a 404 from a page, a guard, folder middleware, JSON, a component with its own script, tests. Copy from it. |
| `examples/calendar` | The example for a content site: groups, nested layouts, icons, client scripts, assets, every page `.prerender()`ed and exported, a sitemap checked against the pages. |
| `crates/sorta-next` | The runtime: `Page`, `Meta`, `Layout`, the prelude, `sorta_next::testing`, `sorta_next::assets`, `sorta_next::export`, `sorta_next::exported`, `sorta_next::compression()`. |
| `crates/sorta-next-build` | `build.rs` helpers: the router from `src/app`, the stylesheet, the client scripts. |
| `crates/sorta-next-macros` | `#[component]`. |
| `vendor/hypertext-macros` | `rsx!`, patched. Never edit without running `just vendor-hypertext-diff` after. |
| `variants/` | An old templating comparison. Ignore it. |
| `MIGRATING.md` | Advice for porting an existing Astro or Next site. Not needed for a new site. |

## Working loop

1. `cargo check -p <site>` after every few edits. Errors point at the tag or prop.
2. `cargo test -p <site>`. Pages are snapshot-tested as HTML: read the snapshot diff, it is
   the rendered page. Accept an intended change with `INSTA_UPDATE=always cargo test -p <site>`.
3. `PORT=4020 cargo run -p <site>` and `curl` a page when you need to see the real response.
   That renders every page. To see what production serves for `.prerender()` pages:
   `cargo run -p <site> -- export /tmp/<site>-export`, then
   `SORTA_NEXT_EXPORT_DIR=/tmp/<site>-export PORT=4020 cargo run -p <site>`. Export again after
   changing a page, or the server answers the old file.
4. Before finishing: `cargo build --workspace` with no warnings, `cargo test --workspace` passing,
   `cargo fmt --all`, and `cargo clippy --workspace -- -D warnings` clean.

`just dev <site>` rebuilds on save (needs `cargo-watch`). `just setup` fetches the Tailwind
binary once per machine.

## Rules

- A new page is a new `page.rs`; never register page routes by hand in `main.rs`.
- Do not work around the framework silently. If a site needs something `CONVENTIONS.md`
  does not cover, say so, then either add it to the framework with a test and a
  `CONVENTIONS.md` entry, or use plain axum and note it.
- A change to a compile-error message needs its `.stderr` regenerated:
  `TRYBUILD=overwrite cargo test -p sorta-next --test ui`.
- Every new framework behaviour gets a test and a line in `CONVENTIONS.md` in the same change.
- Pages are dynamic by default. Add `.prerender()` only to a page that reads nothing from the
  request, state or clock (CONVENTIONS.md, "Static pages and compression").
