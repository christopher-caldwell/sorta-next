# sorta-next-rsx

The `rsx!` and `rsx_borrow!` macros of [sorta-next](https://crates.io/crates/sorta-next). Use
them through `sorta_next::prelude`, not directly: the generated code calls into the
`hypertext` runtime through `sorta_next`, and compiles only in a crate that depends on it.

This crate is a fork of [`hypertext-macros`](https://crates.io/crates/hypertext-macros)
0.12.1 by Vidhan Bhatt, under the MIT licence (upstream's text is in `LICENSE-HYPERTEXT`).
What it changes:

- Component tags build their props through a compile-time-checked builder, so
  `sorta_next::component`s can have optional props with defaults.
- Clearer compile errors for unclosed and mismatched tags, JSX-style `{...}`, unquoted
  punctuation, and inline script (`<script>` without `src`, `on*` attributes,
  `javascript:` URLs), which a strict Content-Security-Policy would block.
- Generated paths go through `::sorta_next::__private::hypertext`, so sites need no
  direct `hypertext` dependency.

`hypertext-macros-0.12.1.patch` is the full diff against upstream's `src/`.
