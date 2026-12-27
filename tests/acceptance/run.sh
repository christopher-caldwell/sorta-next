#!/usr/bin/env bash
# The no-[patch] acceptance test: a new site outside this workspace, depending only on
# sorta-next and sorta-next-build by path, with no [patch] and no vendored crates, must
# build, pass its tests, and serve a page. Run by `just acceptance`.
set -euo pipefail

repo="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
port="${ACCEPTANCE_PORT:-4791}"
server=""
cleanup() {
    if [ -n "$server" ]; then
        kill "$server" 2>/dev/null || true
        wait "$server" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT

cp -R "$repo/tests/acceptance/site" "$work/hello"
cd "$work/hello"
sed "s|@REPO@|$repo|g" Cargo.toml.in > Cargo.toml
rm Cargo.toml.in

# The point of the test: nothing but the two crates, by path.
if grep -q '^\[patch' Cargo.toml || grep -q 'hypertext' Cargo.toml; then
    echo "acceptance: the site's Cargo.toml must not patch or name hypertext" >&2
    exit 1
fi

# Its own target directory under the workspace's, so reruns are incremental and the
# workspace's lockfile and [patch] (none) cannot leak in.
export CARGO_TARGET_DIR="$repo/target/acceptance"
cargo test --quiet
ROUTE_ACCEPTANCE_EXPORT_DIR="$work/article-export" cargo test --quiet --features export generated_routes_export
cargo build --quiet

PORT="$port" "$CARGO_TARGET_DIR/debug/hello" &
server=$!
for _ in $(seq 100); do
    if curl --silent --output /dev/null "http://127.0.0.1:$port/"; then break; fi
    sleep 0.1
done

body="$(curl --silent --fail "http://127.0.0.1:$port/")"
grep -q '<h1>Hello, world</h1>' <<<"$body" || { echo "acceptance: / did not render the component: $body" >&2; exit 1; }
css="$(grep -o 'href="/[^"]*\.css"' <<<"$body" | head -1 | cut -d'"' -f2)"
curl --silent --fail --output /dev/null "http://127.0.0.1:$port$css" || { echo "acceptance: $css not served" >&2; exit 1; }
curl --silent --fail "http://127.0.0.1:$port/about" | grep -q 'nothing but sorta-next' \
    || { echo "acceptance: /about did not render" >&2; exit 1; }
curl --silent --fail "http://127.0.0.1:$port/sitemap.xml" | grep -q '<loc>https://example.com/about</loc>' \
    || { echo "acceptance: /sitemap.xml did not list /about" >&2; exit 1; }
curl --silent --fail "http://127.0.0.1:$port/robots.txt" | grep -q 'Sitemap: https://example.com/sitemap.xml' \
    || { echo "acceptance: /robots.txt did not name the sitemap" >&2; exit 1; }
echo "acceptance: ok (a site with only sorta-next and sorta-next-build builds, passes its tests, and serves /)"

cp src/main.rs "$work/main.rs"
printf '\nfn wrong_arity() { let _ = app::routes::article("first", "second"); }\n' >> src/main.rs
if cargo check --quiet > arity.log 2>&1; then
    echo "acceptance: a single-segment route builder accepted two arguments" >&2
    exit 1
fi
grep -Fq 'takes 1 argument but 2 arguments were supplied' arity.log || { cat arity.log >&2; exit 1; }
mv "$work/main.rs" src/main.rs
echo "acceptance: generated single-segment builder rejected an extra argument"

# Rename the page without touching the link, then update the reference and check again.
mv src/app/about src/app/overview
if cargo check --quiet > rename.log 2>&1; then
    echo "acceptance: the stale ABOUT reference compiled after the page was renamed" >&2
    exit 1
fi
grep -Fq 'cannot find value `ABOUT`' rename.log || { cat rename.log >&2; exit 1; }
sed 's/routes::ABOUT/routes::OVERVIEW/' src/app/page.rs > src/app/page.rs.new
mv src/app/page.rs.new src/app/page.rs
cargo check --quiet
echo "acceptance: stale ABOUT reference failed after rename, OVERVIEW compiled"
