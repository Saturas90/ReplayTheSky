# ISSUE-0002 · Timed evidence

## Anchors

- PROJECT_PLAN.md, task register · 0001 accepted on c5ea619. Rust owns new ingestion and scientific work under ADR-001. Preserve the A1 reference probe.
- src/core/position.ts:36–48 and crates/replay-evidence/src/core/decimal.rs · exact input limits before projection, including the 360° endpoint. Radius policy belongs to 0003.
- docs/issues/ISSUE-0002.md:13–30 · frozen in-memory evidence, exact IDs, duplicate and prefix controls.
- docs/acceptance.md:18–56,99–105,116 · Case A, synthetic schedule, ID1 and TIME1.
- docs/data-sources.md:15–32,52–67 · document identity, authored paraphrases, Fink projection, unknown availability and time scale.
- docs/event-correlation.md:5–18 · inclusive cutoff, synthetic receipts separate from public and measurement time.

## Verification

From crates/replay-evidence use cargo fmt, cargo clippy --locked --all-targets -- -D warnings and cargo test --locked. Check formatting with cargo fmt --check. Run the existing project checks separately. Keep the two delivery variants independent of the UI prototype.

## Out of scope

No live requests, database, general report extraction, astronomical time-scale conversion, or browser. Synthetic A supplies explicit UTC controls.

## Deferred

None.

## Stand

Technical acceptance under the delegated Rust decision on ea6debf plus pre-parity changes. Integration round 1 closed, no blockers. M1, M2, N1 and N2 resolved after manifest check against integration-r1/. See integration-fixes.md in the local gate directory. Confirmed ID1 and TIME1, including preservation of both exact candidate strings through JSON, exact bounds before projection and indexed diagnostics for malformed data. No open findings. ISSUE-0003 can apply the scientific position rules.

The old decoder accepted RA above 360° and Dec beyond a pole when projected onto the endpoint. The regression and five other core tests now pass. Setup used `npm ci --offline --no-audit --no-fund` and `cargo fetch --locked` for one diagnostics dependency. Checked `cargo fmt --check`, `cargo clippy --locked --offline --all-targets -- -D warnings`, `cargo test --locked --offline` (17 regular tests and 1 compile-fail example, two optional private ZTF checks excluded), `npm test -- tests/core` and `npm run check` (64 each). The first format checks saw concurrent demo edits and Windows checkout CRLF. Rechecked on the pre-parity baseline and tracked LF blobs in isolation. No CI workflows, browser or live checks in this scope.

## Earlier preparation

Round 1 closed with no blockers. M1–M3 and N1 implemented against evidence-r1, see findings-r1.md and fixes-r1.md in the local gate logs. Only unrelated web files changed during review. All six Rust checks and the fast checks below passed again. The two-epoch replay at 2026-03-26T08:00:00Z shows both exact strings and unknown historical availability. Next integrate after ISSUE-0001 acceptance and rerun project checks. No change to the shared register or claim of acceptance.

Independent Rust preparation under the owner's language decision. Dependency acceptance and register updates remain with the shared plan. ID1 reproduced with Node JSON.parse on both unquoted tokens. Both became 3367316265315015000.

On d0476a0 plus crates/replay-evidence and fixtures/a/evidence, the initial Rust test run failed on missing modules. After implementation cargo test --locked --offline passed five integration tests and a compile-fail example, cargo clippy --locked --offline --all-targets -- -D warnings and cargo fmt --check passed. cargo run --offline --locked --example replay -- 2026-03-22T04:35:00Z returned the initial and refined centres. npm test -- tests/core passed five separate prototype tests. npm run check stopped on Prettier in eight unrelated files in progress, before ESLint, tsc and tests. No CI workflows present. No browser, SQLite or live tests in this scope.
