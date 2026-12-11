# sorta-next-build

The `build.rs` half of [sorta-next](https://crates.io/crates/sorta-next): generates the
axum router from a site's `src/app` folder, compiles or joins its stylesheet, and embeds
its client scripts, hashed and precompressed.

```rust
// build.rs
fn main() {
    sorta_next_build::generate();                 // src/app -> routes.rs
    sorta_next_build::stylesheet(&["styles/app.css"]); // or tailwind("styles/app.css")
    sorta_next_build::scripts("scripts");         // scripts/*.js -> scripts.rs
}
```

The guide is `CONVENTIONS.md` in the sorta-next crate. MIT licensed.
