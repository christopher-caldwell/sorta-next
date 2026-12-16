# Releasing sorta-next

## Publish one revision

1. Bump all four crate versions together, including the runtime's exact macro pins,
   workspace dependencies, package filename in `justfile`, README and CONVENTIONS.
   Update CHANGELOG and any migration notes. Run `cargo check --workspace` and
   review the lockfile. Search for the old version to catch live examples.
2. Run `just check`. For changes to generated routes or exports, also try a real
   consumer in a disposable checkout before publishing. Use local paths there only.
   Check CI including minimum Rust and advisories. Push the tested revision to main.
3. From that clean revision, run each command after the previous package appears
   in the registry. Substitute the release version in the tag.

```sh
cargo publish --locked -p sorta-next-rsx
cargo publish --locked -p sorta-next-macros
cargo publish --locked -p sorta-next-build
cargo publish --locked -p sorta-next
git tag vX.Y.Z "$(git rev-parse HEAD)"
git push origin vX.Y.Z
```

If interrupted, check which versions crates.io accepted. Resume at the first missing
crate from the same revision. Published contents are immutable. If they need a fix,
release a new shared version.

## Upgrade one site at a time

Start with a small site that exercises the changed behavior. Leave custom integrations
until last. Use each site's deployment instructions and a clean branch from current
main. Record the live revision and rollback deployment ID before changing anything.

- Capture a baseline on the public host. Include uncached health, a rendered page,
  a hashed asset, a missing route, robots and the sitemap. Include a site-specific
  dynamic route if applicable. Use read-only requests without customer data.
- Update both dependency declarations, then run
  `cargo update -p sorta-next -p sorta-next-build` in the site workspace.
  Check the diff for unrelated updates. Commit the manifest and lockfile together.
  Run the site's checks against the published crates. Rebuild any page export with
  the binary. Follow [MIGRATING.md](MIGRATING.md) for version-specific changes.
- Check PR CI and a working preview when available. Verify which branch triggers
  production. A staging service that follows main deploys alongside production.
- After merge, match the production deployment to the merge SHA. Wait for traffic
  to switch. Repeat the baseline checks, then sample again after the page cache
  lifetime. Compare sitemap locations, including child maps, and inspect redirects.
  Check deployment logs and HTTP 5xx responses over the same period. On quiet sites,
  make sure the new service actually received probes before judging it healthy.
- Advance once the new revision stays healthy and differences are explained. On a
  regression, stop the rollout, restore the recorded good deployment, verify recovery
  and revert the site change on main. Check compatibility first if the deployment
  also included migrations. Keep release-specific evidence with the PR or rollout
  report so this guide stays reusable.

## Measuring impact

For a resource comparison, save each deployment's actual start time while it is
live. Railway's deployment update time can change when it is replaced. In the
linked service, get timestamped samples for both versions with the same interval.

```sh
railway metrics --environment production --service "$service" \
  --since "$start" --until "$end" --cpu --memory --http --raw --json
```

Compare equal windows at the same process age, excluding the handoff. Report
request counts alongside average CPU and memory. Separate the warm pre-deploy
reading from this comparison. A restart clears caches, so check process and file
cache logs where available before attributing savings. For a lasting cost claim,
compare full days with similar traffic. Label controlled tests separately.
