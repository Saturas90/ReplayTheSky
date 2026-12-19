# ISSUE-0003 · Candidate paths

## Anchors

- docs/issues/ISSUE-0003.md:11–31 and docs/acceptance.md:44–56 · A2, A3, A6. Synthetic delivery only, no live lookup.
- docs/event-correlation.md:32–39,44–70,74–92 · point-1 request provenance, exact reported bin, uncertainty, origin and candidate reasons. Never infer physical identity.
- docs/data-sources.md:53–65 · cone scope, history replies, filter IDs and missing coverage.
- crates/replay-evidence/src/core/mod.rs:37–171, src/adapters/case_a.rs · snapshot contains only eligible reports and replies. The history's completeBinUtc is scoped to the frozen second. Assumed UTC for the two JD controls.
- docs/issues/ISSUE-0002/kontext.md · prerequisites accepted. Port the position contract and spherical geometry of src/core/position.ts and src/core/angles.ts into the Rust core. Use the same path for CLI and browser. Keep independent controls in tests.

## Checks

From crates/replay-evidence run cargo test --locked --offline --test correlation, cargo fmt, cargo fmt --check and cargo clippy --locked --offline --all-targets -- -D warnings. Keep logs under the local ISSUE-0003 gate directory. Check A6 at adapter and core boundaries, TIME1 by comparing cold, removed and replaced future inputs. Browser verification awaits the corresponding slice.

## Out of scope

General GCN grammar, revisions and retractions, live adapters, persistent storage, UI, and edits to the concurrent plan and ISSUE-0001. No claim of historical availability.

## Deferred

None.

## Stand

Technical acceptance. Round 1 closed with no blockers. Manifest matched integration-r1/. M1–M3 resolved with tests in integration-fixes.md. Exact search tokens accompany the numeric CLI values. Same-ID coordinate differences survive projection. At an exact pole the inclusive comparison uses up to 32 decimal places, otherwise unrepresentable distances stay unresolved. No open findings. ISSUE-0004 can proceed.

On ea6debf plus the pre-parity baseline, two checks initially reproduced an over-cap search and false reply match. A missing motion or shape flag also allowed a search until both became mandatory. The broad suite exposed a browser regression for a disallowed frame. Restored the existing rejection at the UI boundary. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, cargo test --locked --offline (19 regular tests plus one compile-fail example, 2 optional private ZTF checks excluded), npm test -- tests/core and npm run check (64 each) passed. cargo run --offline --locked --quiet --example replay -- <cutoff> --candidates on 2026-03-22 showed zero candidates at 04:35 UTC, one proposed at 08:00 at 2.6824006068″, one supported at 23:10 with physical identity open. No live retrieval. Browser journey and private ZTF checks belong to the next slices.

## Earlier preparation

Round 2 closed without blockers. All findings resolved. Snapshot candidates-r2 matched before the N2 local correction, see findings-r2.md and fixes-r2.md. The full Rust test run passed ten integration tests and a compile-fail example after corrections, with fmt and Clippy clean. Independent Rust preparation on d0476a0 plus the in-progress evidence crate. The shared register still requires acceptance of 0001 and 0002. Integrate the shared policy and distance once available.

The initial test failed to compile before the correlation module existed. All five focused Rust tests and fast checks above then passed. Six cargo run --locked --offline --example replay probes confirmed pending, proposed and supported states including exact boundaries with --candidates and preserved the original output without that option. The example uses provisional Haversine and fixture controls only. npm test -- tests/core passed 13 separate prototype tests. npm run check stopped on 18 unrelated Prettier warnings before lint, type check and suite. No project CI workflows present. No browser or live tests in this scope.

After the parallel formatting changes, npm run check passed formatting, lint, type checking and all 13 prototype tests. The final Rust CLI smoke test returned centreDeg and radiusArcsec for both searches and one supported candidate at 2.6824006068451 arcsec with physical identity open.
