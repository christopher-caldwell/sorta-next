# The pinned Tailwind standalone CLI, fetched by `just setup`.
tailwind_version := "v4.3.5"

# Fetch tools/tailwindcss: the official standalone binary for this machine (macOS or Linux,
# arm64 or x64), checked against the release's SHA-256.
setup:
    #!/usr/bin/env bash
    set -euo pipefail
    case "$(uname -s)" in
        Darwin) os="macos" ;;
        Linux) os="linux" ;;
        *) echo "just setup knows macOS and Linux, not $(uname -s). Set TAILWINDCSS_BIN to a tailwindcss {{tailwind_version}} binary instead." >&2; exit 1 ;;
    esac
    case "$(uname -m)" in
        arm64|aarch64) arch="arm64" ;;
        x86_64|amd64) arch="x64" ;;
        *) echo "just setup knows arm64 and x64, not $(uname -m). Set TAILWINDCSS_BIN to a tailwindcss {{tailwind_version}} binary instead." >&2; exit 1 ;;
    esac
    asset="tailwindcss-$os-$arch"
    # Alpine and other musl systems need the musl build.
    if [ "$os" = "linux" ] && ldd --version 2>&1 | grep -qi musl; then asset="$asset-musl"; fi
    base="https://github.com/tailwindlabs/tailwindcss/releases/download/{{tailwind_version}}"
    mkdir -p tools
    tmp="tools/tailwindcss.download"
    trap 'rm -f "$tmp" tools/sha256sums.txt' EXIT
    curl --fail --location --silent --show-error --proto '=https' -o "$tmp" "$base/$asset"
    curl --fail --location --silent --show-error --proto '=https' -o tools/sha256sums.txt "$base/sha256sums.txt"
    just _verify "$asset" "$tmp" tools/sha256sums.txt
    chmod +x "$tmp"
    mv "$tmp" tools/tailwindcss
    echo "tools/tailwindcss: $asset {{tailwind_version}}, $(tools/tailwindcss --help 2>&1 | head -1)"

# Fails unless `file` has the SHA-256 that `sums` lists for `asset`.
_verify asset file sums:
    #!/usr/bin/env bash
    set -euo pipefail
    expected="$(awk -v name="{{asset}}" '$2 == name || $2 == "./"name || $2 == "*"name { print $1 }' "{{sums}}")"
    if command -v sha256sum >/dev/null; then
        actual="$(sha256sum "{{file}}" | awk '{ print $1 }')"
    else
        actual="$(shasum -a 256 "{{file}}" | awk '{ print $1 }')"
    fi
    if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
        echo "Checksum mismatch for {{asset}} {{tailwind_version}}: expected '${expected}', got '${actual}'. Not installed." >&2
        exit 1
    fi

# The published crates, in dependency order.
crates := "sorta-next-rsx sorta-next-macros sorta-next-build sorta-next"
packages := "-p sorta-next-rsx -p sorta-next-macros -p sorta-next-build -p sorta-next"
# The oldest Rust the crates support: keep in step with `rust-version` in Cargo.toml.
msrv := "1.88.0"

# Everything CI runs, in order: formatting, lints, tests (with the compile-fail tests on
# the pinned toolchain), the no-[patch] acceptance site, docs, packaging.
check: fmt-check clippy test acceptance docs package

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all --check

clippy:
    cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
    cargo test --workspace --all-features

# A new site outside this workspace, depending only on sorta-next and sorta-next-build by
# path, with no [patch]: it must build, pass its tests, and serve a page.
acceptance:
    tests/acceptance/run.sh

# The API docs, as docs.rs will build them, with warnings as errors.
docs:
    RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features {{packages}}

# Package every crate as crates.io would receive it, and build each package from its
# tarball (cargo resolves the not-yet-published sibling crates from the packages it made).
package:
    cargo package --quiet --allow-dirty {{packages}}
    @for c in {{crates}}; do printf '%-18s %s\n' "$c" "$(cargo package --allow-dirty --list -p $c | wc -l | tr -d ' ') files, $(du -h target/package/$c-0.0.11.crate | cut -f1)"; done

# The crates build and their tests pass on the minimum supported Rust (the compile-fail
# tests skip themselves: their messages are recorded for the pinned compiler).
msrv:
    rustup toolchain install {{msrv}} --profile minimal --no-self-update
    cargo +{{msrv}} test --all-features {{packages}}

# RustSec advisories for every dependency in Cargo.lock (needs cargo-deny).
audit:
    cargo deny check advisories

# Run an example and rebuild on save: just dev calendar | notes (needs cargo-watch).
dev name="calendar":
    cargo watch -q -w crates -w examples/{{name}} -x "run -q -p {{name}}"

# Show the router generated from an example's src/app.
routes name="notes":
    cargo build -q -p {{name}} && cat target/debug/build/{{name}}-*/out/routes.rs

# Rewrite crates/sorta-next-rsx/hypertext-macros-0.12.1.patch, the record of how the fork
# differs from upstream, after editing crates/sorta-next-rsx/src.
rsx-diff version="0.12.1":
    #!/usr/bin/env bash
    set -euo pipefail
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    just _upstream-macros {{version}} "$work"
    mv "$work/hypertext-macros-{{version}}" "$work/a"
    mkdir "$work/b" && cp -R crates/sorta-next-rsx/src "$work/b/src"
    (cd "$work" && LC_ALL=C diff -ruN a/src b/src | sed -E 's/^((\+\+\+|---) [^	]*)	.*/\1/' > "{{justfile_directory()}}/crates/sorta-next-rsx/hypertext-macros-{{version}}.patch") || true
    echo "crates/sorta-next-rsx/hypertext-macros-{{version}}.patch: $(grep -c '^@@' crates/sorta-next-rsx/hypertext-macros-{{version}}.patch) hunks"

# Re-fork the macros from another hypertext-macros release: upstream's src plus the
# recorded patch. Then set `hypertext = "=<version>"` in crates/sorta-next/Cargo.toml,
# rename the patch file, and run `just check`. Hunks that no longer apply are reported.
rsx-refork version from="0.12.1":
    #!/usr/bin/env bash
    set -euo pipefail
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    just _upstream-macros {{version}} "$work"
    (cd "$work/hypertext-macros-{{version}}" && patch -p1 --no-backup-if-mismatch < "{{justfile_directory()}}/crates/sorta-next-rsx/hypertext-macros-{{from}}.patch")
    rm -rf crates/sorta-next-rsx/src
    cp -R "$work/hypertext-macros-{{version}}/src" crates/sorta-next-rsx/src
    echo "crates/sorta-next-rsx/src is hypertext-macros {{version}} with the fork's changes."

# Unpack upstream hypertext-macros <version> into <dir>, downloading it if cargo has not.
_upstream-macros version dir:
    #!/usr/bin/env bash
    set -euo pipefail
    crate="$(ls "${CARGO_HOME:-$HOME/.cargo}"/registry/cache/*/hypertext-macros-{{version}}.crate 2>/dev/null | head -1 || true)"
    if [ -z "$crate" ]; then
        crate="{{dir}}/upstream.crate"
        curl --fail --location --silent --show-error --proto '=https' -o "$crate" "https://static.crates.io/crates/hypertext-macros/hypertext-macros-{{version}}.crate"
    fi
    tar -xzf "$crate" -C "{{dir}}"
