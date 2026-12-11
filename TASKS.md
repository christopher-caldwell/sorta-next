# Build tasks

Two tasks, in this order. Task 1 locks in today's behaviour with tests; Task 2 then changes
the styling, and the tests show exactly what moved.

Read `CONVENTIONS.md` first. It is the contract for how a site is written.

## Ground rules

- Write only inside this workspace (`rust-pages-demo/`).
- The real CC Calendar project at `/Users/christophercaldwell/Code/business/internal/tooling/scheduler`
  is **read-only**. Do not edit it, build it, or install anything in it.
- This is not a git repository. Do not create one, and do not commit.
- The design decisions below are made. If one turns out to be wrong or impossible, stop on
  that item, say why in the report, and carry on with the rest. Do not quietly substitute a
  different design.
- No new dependencies beyond the ones named here without saying so in the report.
- `cargo build --workspace` and `cargo test --workspace` must finish with no warnings and no
  failures when you are done.
- Servers may already be running on ports 4001-4004 and 4010. You may restart the one on
  4010 (`calendar`). Stop any server you start.

## What exists

| Path | What it is |
|---|---|
| `crates/sorta-next` | Runtime: `Page`, `Meta`, `with_layout`, the prelude, SVG and Open Graph attributes |
| `crates/sorta-next-macros` | `#[component]` |
| `crates/sorta-next-build` | Build-time router generator, called from a site's `build.rs` |
| `vendor/hypertext-macros` | Patched copy of hypertext's macros (component tags call a builder) |
| `examples/calendar` | The CC Calendar site ported to this framework. Its CSS, fonts, images and client JS in `static/` are copied from the Astro build. |
| `variants/*` | Four earlier templating experiments. Leave them alone except to keep them building. |

---

## Task 1: Tests

The framework has no tests. Compiler errors and rendered HTML are the two things an LLM
works against, so those are what get locked in.

### 1a. Router generator (`crates/sorta-next-build`)

Refactor so the generation is a pure function that tests can call:
`pub fn generate_from(app_dir: &Path) -> String` returns the generated source, and
`generate()` becomes a thin wrapper that reads the env vars, calls it, and writes the file.
Behaviour must not change.

Unit-test the URL mapping:

| Directory under `src/app` | URL |
|---|---|
| (root) | `/` |
| `about` | `/about` |
| `blog/[slug]` | `/blog/{slug}` |
| `docs/[...rest]` | `/docs/{*rest}` |
| `(policy)/privacy` | `/privacy` |
| `(marketing)` with a `page.rs` directly inside | `/` |
| `shop/(sale)/[id]` | `/shop/{id}` |

Test `generate_from` against a temporary directory tree (use the `tempfile` crate as a
dev-dependency) and assert on the generated source:

- a `page.rs` produces a `GET` route at the right URL;
- a `layout.rs` wraps its directory's router with `with_layout`;
- `not_found.rs` is used only at the root;
- a directory with no `page.rs` produces no route of its own but its children still do;
- two pages that map to the same URL (for example `about/page.rs` and
  `(group)/about/page.rs`) fail generation with a message naming both files. This check
  does not exist yet: **add it**. Today axum panics at startup instead.

### 1b. Runtime (`crates/sorta-next`)

Add a test helper module behind a `testing` cargo feature (so sites enable it only in
dev-dependencies):

```rust
pub mod testing {
    /// What a GET returned. `body` is the raw response body.
    pub struct Rendered { pub status: StatusCode, pub headers: HeaderMap, pub body: String }

    /// Sends a GET through the router in-process. No port, no server.
    pub async fn get(router: &Router, path: &str) -> Rendered;

    /// The HTML with one tag per line, so a snapshot diff is readable. Deterministic.
    /// It must not change any content, only insert newlines between tags.
    pub fn pretty(html: &str) -> String;

    /// Every internal URL in the HTML: `href`, `src` and each `srcset` entry that starts
    /// with `/`. No external URLs, no `mailto:`, no fragments. Deduplicated, in order.
    pub fn internal_links(html: &str) -> Vec<String>;
}
```

Use `tower::ServiceExt::oneshot` for `get`. Unit-test `pretty` and `internal_links`.

Then test the runtime itself with small hand-built routers (no generated code needed):

- a `Page` inside one layout is wrapped; inside two nested layouts it is wrapped innermost
  first, outermost last;
- `meta.path` is the request path;
- `Page::head` reaches the layout as `meta.head`, and two calls append;
- `.status(...)` survives the layout;
- a response that is not a `Page` (a redirect, plain text) passes through a layout
  byte-for-byte, headers included;
- the fallback page is wrapped by the layout;
- `Content-Length`, if present, matches the wrapped body.

### 1c. Component macro errors (`crates/sorta-next`)

Compile-fail tests with the `trybuild` crate in `crates/sorta-next/tests/ui/`. Compiler messages
are the interface here, so each case has a checked-in `.stderr`.

Must pass (`tests/ui/pass/`):

- required props only;
- `Option` prop omitted, set with a plain value, and set through `maybe_name=(...)`;
- `#[default]` and `#[default(value)]` props omitted and set;
- children together with an omitted default prop (this is the case the vendored patch exists for);
- markup passed as a prop (`header=(rsx! { ... })`);
- a component used inside another component.

Must fail (`tests/ui/fail/`), one file each:

- missing required prop;
- unknown prop name;
- prop of the wrong type;
- children given to a component with no `children` parameter;
- no children given to a component that requires them;
- `#[default = "x"]` (the name-value form the macro rejects);
- a `self` parameter;
- a `&mut` prop;
- a destructured parameter (`(a, b): (u8, u8)`).

In the report, quote the key line of each failing case's message and say whether a reader
could find the fix from it. Do not try to improve the messages in this task.

`.stderr` files depend on the compiler version. Add a `rust-toolchain.toml` at the
workspace root pinning the toolchain you ran them with, and a one-line comment saying why.

### 1d. The calendar site (`examples/calendar`)

Tests live in `src/tests.rs`, declared from `main.rs` as `#[cfg(test)] mod tests;`. To make
that possible, pull the router construction out of `main` into
`fn router() -> axum::Router` (state applied) in `main.rs`. Do not split the crate into a
library.

Use `insta` (dev-dependency) for snapshots, stored where insta puts them by default.

- One snapshot per page of `pretty(body)`: `/`, `/manage`, `/privacy`, `/sms-terms`, and a
  missing path. Assert the status too (200, 200, 200, 200, 404).
- `/robots.txt` is 200, `text/plain`, body snapshotted.
- `/privacy/` (trailing slash) is 404.
- Link check: for every page above, every URL from `internal_links` returns a status below
  400 from the router. This will fail today on at least the sitemap reference if it counts
  `robots.txt`; it only needs to cover HTML pages. If it finds real broken links in the
  pages, fix the page and say so in the report.

### Task 1 is done when

- `cargo test --workspace` passes with no warnings.
- `CONVENTIONS.md` has a short "Tests" section: how a site declares `tests.rs`, the three
  helpers, how to accept a changed snapshot (`INSTA_UPDATE=always cargo test`, or
  `cargo insta accept` if installed), and how to regenerate `.stderr` files
  (`TRYBUILD=overwrite`).
- The snapshots are checked in and reflect the site **before** Task 2.

---

## Task 2: Tailwind 4 without Node

Today the calendar site's CSS is three files copied out of the Astro build, which means the
site cannot change a class without Node. Replace that with the Tailwind 4 standalone
binary, run from `build.rs`, scanning the `.rs` files.

### Decisions

1. **Binary, not npm.** The standalone `tailwindcss` executable from the official GitHub
   releases (`tailwindlabs/tailwindcss`). The user has approved downloading it. Use the
   latest stable 4.x release for `macos-arm64`.
2. **Where it lives.** `tools/tailwindcss` in the workspace root, fetched by a `just setup`
   recipe that pins the version, downloads from the official release URL only, and checks
   the SHA-256 against the release's published checksum file before marking it executable.
   If the checksum does not match, fail and delete the file.
3. **Who runs it.** A new function in `crates/sorta-next-build`:

   ```rust
   /// Compiles `input` (relative to the crate) with Tailwind and writes `styles.rs` to OUT_DIR.
   pub fn tailwind(input: &str);
   ```

   - Finds the binary in this order: `TAILWINDCSS_BIN` env var, `tools/tailwindcss` in the
     workspace root, then `PATH`.
   - If none is found, the build fails with one clear message that says to run `just setup`.
   - Minifies when `PROFILE` is `release`.
   - Emits `cargo:rerun-if-changed` for the input file's directory and for `src/`.
   - Writes `$OUT_DIR/styles.rs` containing:
     `pub const CSS: &str` (the compiled stylesheet) and
     `pub const HREF: &str` (`/styles.<first 10 hex chars of the SHA-256 of CSS>.css`).
   - If Tailwind exits non-zero, the build fails and shows Tailwind's stderr.
4. **How a site uses it.** `build.rs` calls `sorta_next_build::tailwind("styles/app.css")`.
   `main.rs` has `mod styles { include!(concat!(env!("OUT_DIR"), "/styles.rs")); }` and adds
   the route itself, as plain axum: `GET styles::HREF` returning `styles::CSS` with
   `content-type: text/css; charset=utf-8` and
   `cache-control: public, max-age=31536000, immutable`. The layout links `crate::styles::HREF`.
   The framework does not add the route for the site.
5. **One stylesheet per site.** Remove the per-page stylesheet links that `Page::head` is
   currently used for in the calendar (`index` CSS, the policy CSS and `policy_styles()`).
   `Page::head` itself stays; the two pages still use it for their script tags.

### The stylesheet: `examples/calendar/styles/app.css`

- `@import "tailwindcss";`
- `@source` lines so Tailwind scans `../src` **and the copied client scripts in
  `../static/*.js`**. Those scripts build DOM with Tailwind classes that appear nowhere in
  the Rust files; without this the booking widget loses its styles.
- `@theme` with the brand tokens from the real project's `web/tailwind.config.mjs`:

  | Token | Value |
  |---|---|
  | `--color-background` | `#1A1A1A` |
  | `--color-text` | `#FCEEBB` |
  | `--color-primary` | `#F58220` |
  | `--color-secondary` | `#FFC20E` |
  | `--color-surface` | `#1E1E1E` |
  | `--font-heading` | `"Montserrat Variable", Montserrat, sans-serif` |
  | `--font-sans` | `"Inter Variable", Inter, system-ui, sans-serif` |

- Port the real project's `web/src/styles/global.css` (convert Tailwind 3 syntax such as
  `theme('colors.primary')` to the Tailwind 4 form). Port only the rules the calendar's
  markup or scripts use; list what you left out.
- Port the scoped `<style>` blocks from `web/src/layouts/PolicyLayout.astro` and
  `web/src/components/ui/LogoLockup.astro` (and any other component with one) as ordinary
  rules, then **remove every `data-astro-cid-*` attribute** from the Rust markup. They only
  existed to match Astro's scoped selectors.
- `@font-face` rules for Inter Variable and Montserrat Variable pointing at the `.woff2`
  files already in `static/`, served under `/assets`. Keep the `latin` and `latin-ext`
  subsets with their `unicode-range` (copy the ranges from the old built CSS). Delete the
  other subset files (cyrillic, greek, vietnamese) from `static/`.
- Delete the three copied `.css` files from `static/` when the new stylesheet is in place.

### Tailwind 3 to 4 differences

The markup was written for Tailwind 3. The look must not change. Handle the renamed and
re-scaled utilities from Tailwind's upgrade guide (`rounded-sm`, `shadow-sm`, `ring`,
`outline-none`, the default border colour, and so on):

- In the Rust markup, rename the class to its Tailwind 4 equivalent.
- The copied `.js` files cannot be edited sensibly. If they use a class whose meaning
  changed, restore the old meaning for that class with a theme override in `app.css`, in
  one block clearly marked as temporary until the scripts are rebuilt from source.
- List every rename and every override in the report.

### How to check it

1. **Class coverage.** Write a throwaway script (keep it out of the workspace, in the
   scratchpad) that extracts every class selector from the three old CSS files and from the
   new compiled CSS. Every class in the old set must be in the new set, apart from Astro's
   scoped ones. Report the counts and any that are missing with the reason.
2. **Screenshots.** Before deleting the old CSS, capture each of the five pages with
   headless Chrome (`/Applications/Google Chrome.app`) at 1280x900 and 390x844. Capture
   again afterwards. Look at each pair and report any visible difference. Note that the
   booking widget shows an error state because there is no API here, so most of the index
   page's interface is hidden; the class coverage check is what protects it.
3. **Snapshots.** Update the Task 1 snapshots. The diff should show only: the stylesheet
   links, the removed `data-astro-cid-*` attributes, and the renamed classes. Report
   anything else that changed.
4. **Build cost.** Report how long `sorta_next_build::tailwind` adds to a build after a one-line
   markup change.
5. **Failure messages.** Temporarily point `TAILWINDCSS_BIN` at a missing file, and
   separately put a syntax error in `app.css`. Report the build output for both.

### Task 2 is done when

- No `.css` file copied from Astro remains in `examples/calendar/static/`.
- `cargo build --workspace` and `cargo test --workspace` pass with no warnings.
- The calendar server runs, the stylesheet is served at its hashed URL with the cache
  header, and the five pages look the same as before.
- `CONVENTIONS.md` has a "Styles" section: `just setup`, the `build.rs` line, the
  `mod styles` include and route, where the theme lives, and the fact that Tailwind sees
  only complete class names written as plain strings (so `class={ "text-" (colour) }` will
  not generate a rule).
- The `justfile` has `setup`, and `dev` works for the calendar site.

---

## Report

When both tasks are done, report in plain prose:

1. **Result** per task: what passes, with the test counts.
2. **Deviations**: anything you did differently from this document, and why.
3. **Findings**: the compile-error quotes from 1c; the renames, overrides and left-out
   rules from Task 2; the class-coverage numbers; screenshot differences; build cost.
4. **Problems**: anything that does not work, was skipped, or was not verified. Say so plainly.
5. **Suggestions**: framework changes this work suggested but that were out of scope.
