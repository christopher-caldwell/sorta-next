//! Compile tests for `#[component]` and component tags. The compiler's messages are the
//! interface here, so every failing case has a checked-in `.stderr`.
//! Regenerate them with `TRYBUILD=overwrite cargo test -p sorta-next --test ui`.
//!
//! The messages are recorded for one compiler: the `channel` in the repository's
//! `rust-toolchain.toml`. On any other compiler (the minimum-version check, a published
//! copy of this crate) the test says so and passes without running.

use std::{path::Path, process::Command};

#[test]
fn ui() {
    if let Some(reason) = other_compiler() {
        eprintln!("skipping the compile-fail tests: {reason}");
        return;
    }
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass/*.rs");
    cases.compile_fail("tests/ui/fail/*.rs");
}

/// Why the recorded messages cannot be compared here, if they cannot.
fn other_compiler() -> Option<String> {
    let toolchain = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rust-toolchain.toml");
    let Ok(text) = std::fs::read_to_string(&toolchain) else {
        return Some("no rust-toolchain.toml beside this crate".into());
    };
    let channel = text.lines().find_map(|line| {
        let value = line.trim().strip_prefix("channel")?.trim().strip_prefix('=')?;
        Some(value.trim().trim_matches('"').to_owned())
    })?;
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let output = Command::new(rustc).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&output.stdout).into_owned();
    let pinned = format!("rustc {channel} ");
    (!version.starts_with(&pinned))
        .then(|| format!("they are recorded for rustc {channel}, this is {}", version.trim()))
}
