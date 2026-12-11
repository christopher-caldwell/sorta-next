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

# Run a site or variant and rebuild on save: just dev calendar | maud | rsx | askama | minijinja
dev name="calendar":
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -d "sites/{{name}}" ]; then dir="sites/{{name}}"; package="{{name}}"; else dir="variants/{{name}}"; package="demo-{{name}}"; fi
    exec cargo watch -q -w crates -w "$dir" -x "run -q -p $package"

# Run all four variants side by side on ports 4001-4004.
all:
    cargo build --workspace
    for v in maud rsx askama minijinja; do ./target/debug/demo-$v & done; wait

# Show the router generated from a variant's src/app.
routes variant="maud":
    cargo build -q -p demo-{{variant}} && cat target/debug/build/demo-{{variant}}-*/out/routes.rs

# Re-create vendor/hypertext-macros from a released version plus vendor/hypertext-macros.patch.
# For upgrading hypertext: bump it in Cargo.toml, run `cargo fetch`, then this with the new
# version. If the patch no longer applies, `patch` says which hunks to redo by hand.
vendor-hypertext version="0.12.1":
    #!/usr/bin/env bash
    set -euo pipefail
    crate="$(ls "${CARGO_HOME:-$HOME/.cargo}"/registry/cache/*/hypertext-macros-{{version}}.crate 2>/dev/null | head -1)"
    if [ -z "$crate" ]; then
        echo "hypertext-macros {{version}} is not in cargo's cache. Set hypertext to that version in Cargo.toml and run 'cargo fetch' first." >&2
        exit 1
    fi
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    tar -xzf "$crate" -C "$work"
    (cd "$work/hypertext-macros-{{version}}" && patch -p1 --no-backup-if-mismatch < "{{justfile_directory()}}/vendor/hypertext-macros.patch")
    rm -rf vendor/hypertext-macros
    mv "$work/hypertext-macros-{{version}}" vendor/hypertext-macros
    echo "vendor/hypertext-macros is {{version}} with the pages patch. Run 'cargo test --workspace'."

# After editing vendor/hypertext-macros by hand: rewrite the patch file from it.
vendor-hypertext-diff version="0.12.1":
    #!/usr/bin/env bash
    set -euo pipefail
    crate="$(ls "${CARGO_HOME:-$HOME/.cargo}"/registry/cache/*/hypertext-macros-{{version}}.crate | head -1)"
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    tar -xzf "$crate" -C "$work"
    mv "$work/hypertext-macros-{{version}}" "$work/a"
    mkdir "$work/b" && cp -R vendor/hypertext-macros/src "$work/b/src"
    (cd "$work" && diff -ru a/src b/src > "{{justfile_directory()}}/vendor/hypertext-macros.patch") || true
    echo "vendor/hypertext-macros.patch: $(grep -c '^@@' vendor/hypertext-macros.patch) hunks"
