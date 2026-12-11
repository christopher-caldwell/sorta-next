# Porting an existing site to sorta-next

Advice for moving an Astro or Next site onto sorta-next, from porting a 23-page Astro site.
Nothing here is a framework feature: sorta-next has none for migration. Everything the port
uses is the ordinary API in [CONVENTIONS.md](CONVENTIONS.md); read that first.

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
| A validator middleware (weak `ETag`, 304) around the rendered pages | Delete it: `app::router()` gives every 200 page one, after the layouts |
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

1. **Markup.** Dump every page (a test that writes `get(&router(), path).body` to files) and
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

- **Dynamic pages are compressed per request**, at the fastest level, with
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
