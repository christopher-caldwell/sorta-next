//! Compile tests for `#[component]` and component tags. The compiler's messages are the
//! interface here, so every failing case has a checked-in `.stderr`.
//! Regenerate them with `TRYBUILD=overwrite cargo test -p sorta-next --test ui`.
//!
//! This driver lives inside `tests/ui` (cargo runs `tests/<dir>/main.rs` as the test `ui`), so
//! leaving the folder out of a copy leaves out the whole check: the messages are recorded for
//! one compiler version.

#[test]
fn ui() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/ui/pass/*.rs");
    cases.compile_fail("tests/ui/fail/*.rs");
}
