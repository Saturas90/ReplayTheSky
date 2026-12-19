# Replay evidence

This crate decodes embedded Case A evidence at a synthetic cutoff. The TypeScript probe remains the reference for the ISSUE-0001 position contract.

## Run

Install a Rust toolchain supporting edition 2024 and Cargo. From this directory run

```sh
cargo run --locked --example replay -- 2026-03-22T04:35:00Z
cargo run --locked --example replay -- 2026-03-26T08:00:00Z --two-epochs
```

The argument is an RFC 3339 cutoff. The example prints a JSON snapshot. The second command selects the separate two-epoch schedule. Add `--candidates` for candidate evaluation.

```sh
cargo run --locked --example replay -- 2026-03-22T04:35:00Z --candidates
cargo run --locked --example replay -- 2026-03-22T08:00:00Z --candidates
cargo run --locked --example replay -- 2026-03-22T23:10:00Z --candidates
```

On March 22 at 04:35 UTC the refined search is pending and there is no candidate. At 08:00 the first detection becomes a candidate. At 23:10 a report adds support. Physical identity stays open. The CLI and browser share the Rust point-1 decision and great-circle separation. The frozen report schema requires explicit shape and motion fields and uses degrees and arcseconds.

## Browser preview

From the repository root, install Node 26 and a Rust 2024 toolchain with Cargo, then provision dependencies:

```sh
npm ci --no-fund --no-audit
cargo fetch --locked --manifest-path crates/replay-evidence/Cargo.toml
npm run demo
```

Open http://127.0.0.1:4183/. The launcher `scripts/rust-ui.mjs` detects a local toolchain if `cargo` is missing from PATH. The preview loads optional `.local/demo` data at runtime or the directory set by `REPLAY_DIR`. A clean checkout contains neither the private package nor ZTF images. With a matching package it can show two 63×63 ZTF image trios via Fink at 08:00 UTC on 22 and 26 March. Missing packages or mismatched images leave slots without pixels and explain why. There is no automatic synthetic replacement.

The normal preview starts and resets at 08:01 on 22 March with the first image trio when available. The initial visible 30-hour window runs from 08:00 on 21 March to 14:00 on 22 March UTC. Five milestones run from the 13:02 alert on 21 March to 08:00 on 26 March. Left and Right on the focused timeline move one minute. **Previous change** and **Next change** jump between milestones. `npm run demo:rust:synthetic` and `npm run demo:rust:pilot` start at 04:34 with the first alert at 13:05. Synthetic test images begin at 08:05. The pilot has no pixels. Both use port 4183. Stop with Ctrl+C. `npm run verify` runs the Rust checks on a separate loopback server at port 4184. `npm run demo:rust` is an alias for the default. See [UI demo](../../docs/ui-demo.md) for setup.

Rust uses fixed Case A evidence and reads optional synthetic `sample-markers.json` and bound images from the package. This is not a general import. Without a package it uses embedded sample markers and no images. A valid manifest without valid markers leaves the sample layer absent. Images are delivered inline. Rust retains its own explanations and measurement precision.

Identity is checked against the local package with separate SHA-256 values. There is no independent FITS or WCS registration, no claim of historical or live availability and no distribution of raw data. The TypeScript probe remains available for A1.

The ZTF integration checks recorded 64 Vitest and 11 Chromium tests. Rust passed 16 regular tests and one compile-fail test, with two additional tests and Chromium run when the private standard package was present. Pixel comparisons covered widths 1280, 390, 360 and 1672. See `../../.gate-logs/ztf-rust/ts-verify.log`, `rust-verify.log` and `screens-live.log`. Earlier checks are recorded in the UI demo.

## Check

For browser checks install Chromium with `npm exec -- playwright install chromium --only-shell`.

From the repository root, `npm test` runs Rust and Vitest. `npm run verify` includes lint, both suites and Chromium checks on isolated port 4184. See [UI demo](../../docs/ui-demo.md#tests) for filters, data and evidence.

From this directory run

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Sources and limits

The selection draws on [GCN 44068](https://gcn.nasa.gov/circulars/44068), [GCN 44075](https://gcn.nasa.gov/circulars/44075) and [GCN 44084](https://gcn.nasa.gov/circulars/44084), and ZTF observations accessed through [Fink](https://doc.ztf.fink-broker.org/). The [acceptance notes](../../docs/acceptance.md#case-a) specify the selected facts and the [source notes](../../docs/data-sources.md) describe their provenance and limits.

Delivery times are synthetic. The pilot schedules 44068 at 13:05 UTC on March 21, 44075 at 04:35, the cone and first measurement at 08:00, and 44084 at 23:10 on March 22. The two-epoch variant adds the second measurement on March 26 at 08:00 UTC. Historical archive availability of the selected optical measurements is unknown.

The Case A preparation uses frozen in-memory evidence and does not perform live requests, general report extraction, or astronomical time-scale conversion. The crate also provides SQLite storage for local evidence and bounded frozen evaluation as described in [ADR-004](../../docs/architecture.md#adr-004--append-only-evidence-and-reversible-decisions).
