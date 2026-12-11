//! The framework's compression crates must be the versions tower-http's compression uses, so
//! a site links one copy of each. Checked against this repository's lockfile, from an example
//! site, so it never runs in a workspace that copied the framework crates (whose lockfile
//! has duplicates of its own that are none of the framework's business).

#[test]
fn one_brotli_and_one_tower_http() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let lock = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    for name in ["brotli", "brotli-decompressor", "flate2", "tower-http"] {
        let versions: Vec<&str> = lock
            .split("[[package]]")
            .filter(|package| package.contains(&format!("\nname = \"{name}\"\n")))
            .filter_map(|package| package.lines().find_map(|line| line.strip_prefix("version = ")))
            .collect();
        assert_eq!(versions.len(), 1, "{name} is locked at {versions:?}: align its major version with tower-http's");
    }
}
