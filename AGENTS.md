# sorta-next: file-routed HTML on axum

A small Rust framework: files under a site's `src/app` become routes, layouts wrap them,
and markup is written in `rsx!` with checked components. Everything else is plain axum. No
Node, no client framework.

**Read [CONVENTIONS.md](CONVENTIONS.md) before writing any site code.** It is short, and it
is the whole API. When the compiler rejects something, check its "When the compiler says"
table before reading framework source. A site in another repository depends on the crates
(CONVENTIONS, "Adding sorta-next to a project"); it never copies them.

## Where things are

| Path | What |
|---|---|
| `examples/notes` | The example for server-side work: state, a form, a 404 from a page, a guard, folder middleware, JSON, a component with its own script, tests. Copy from it. |
| `examples/calendar` | The example for a content site: groups, nested layouts, icons, client scripts, assets, every page `.prerender()`ed and exported, a sitemap checked against the pages. |
| `crates/sorta-next` | The runtime: `Page`, `Meta`, `Layout`, the prelude, `sorta_next::testing`, `assets`, `export`, `exported`, `compression()`. |
| `crates/sorta-next-build` | `build.rs` helpers: the router from `src/app`, the stylesheet, the client scripts. |
| `crates/sorta-next-macros` | `#[component]`. |
| `crates/sorta-next-rsx` | `rsx!` and `rsx_borrow!`, forked from hypertext-macros. After editing its `src`, run `just rsx-diff`. |
| `tests/acceptance` | A site outside the workspace that depends only on the published crates' paths (`just acceptance`). |
| `MIGRATING.md` | Advice for porting an existing Astro or Next site. Not needed for a new site. |
| `RELEASING.md` | Publish the four crates together and verify one site at a time. |

## Working loop

1. `cargo check -p <site>` after every few edits. Errors point at the tag or prop.
2. `cargo test -p <site>`. Pages are snapshot-tested as HTML: read the snapshot diff, it is
   the rendered page. Accept an intended change with `INSTA_UPDATE=always cargo test -p <site>`.
3. `PORT=4020 cargo run -p <site>` and `curl` a page when you need to see the real response.
   That renders every page. To see what production serves for `.prerender()` pages:
   `cargo run -p <site> -- export /tmp/<site>-export`, then
   `SORTA_NEXT_EXPORT_DIR=/tmp/<site>-export PORT=4020 cargo run -p <site>`. Export again
   after changing a page, or the server answers the old file.
4. Before finishing: `just check` (fmt, clippy with `-D warnings`, all tests, the
   acceptance site, docs, packaging). `just fmt` formats.

`just dev <example>` rebuilds on save (needs `cargo-watch`). `just setup` fetches the
Tailwind binary once per machine.

## Rules

- A new page is a new `page.rs`; never register page routes by hand in `main.rs`.
- Do not work around the framework silently. If a site needs something `CONVENTIONS.md`
  does not cover, say so, then either add it to the framework with a test and a
  `CONVENTIONS.md` entry, or use plain axum and note it.
- No framework feature exists only to ease migration from one particular other framework.
- A change to a compile-error message needs its `.stderr` regenerated:
  `TRYBUILD=overwrite cargo test -p sorta-next --test ui` (on the pinned toolchain).
- Every new framework behaviour gets a test, a line in `CONVENTIONS.md` and a line in
  `CHANGELOG.md` in the same change.
- Pages are dynamic by default. Add `.prerender()` only to a page that reads nothing from the
  request, state or clock (CONVENTIONS.md, "Static pages and compression").
- The four crates share one version. Never add `[patch]` or `publish = false` to them.
