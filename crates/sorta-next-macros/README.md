# sorta-next-macros

`#[component]` for [sorta-next](https://crates.io/crates/sorta-next): turns a function
into a tag for `rsx!`, with required, optional (`Option`) and defaulted (`#[default]`)
props, checked at compile time at the tag. Use it through `sorta_next::prelude`; the code
it generates needs `sorta-next`.

The guide is `CONVENTIONS.md` in the sorta-next crate. MIT licensed.
