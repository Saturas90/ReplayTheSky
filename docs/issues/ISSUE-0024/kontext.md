# ISSUE-0024 · Rust ownership and failure handling

## Anchors

Paths are relative to `crates/replay-evidence/`. Line numbers are anchors from a point-in-time scan and may move.

- `src/core/position.rs:22` `right_ascension` and `tests/core.rs:297` coordinate limits cover negative underflow and zero normalization.
- `src/core/reports.rs:92` `discrepancies` and `tests/circulars.rs:449` scoped triggers concern event selection.
- `src/adapters/case_a/ztf.rs:190` `decode_samples` and `src/adapters/case_a/ztf/tests.rs:35` and `:63` cover trimmed output and invalid marker sets.
- `src/adapters/circulars/mod.rs:58` `extract` preserves event and serialized detail. `tests/circulars.rs:129` checks original reporting clauses.
- `tests/support/scratch.rs:8` and `:18` cover setup and teardown. `examples/browser_controls.rs:12` is a separate control program.

## Verification

From the crate root run `rg -n -o -g '*.rs' '\.(clone|unwrap)\s*\(\s*\)' src examples tests` to list each match separately. Classify test modules under `src` with the tests. The first scan (`initial-inventory.txt` in the issue gate folder) found 490 of 496 direct unwrap matches in tests, three in the browser control generator, one in the compile-fail example and two in the library. Recount before implementation because the reconciliation tests are evolving. Counts alone say nothing about ownership or safety.

For implementation, start in the crate with `cargo test --locked --offline --test core coordinate_limits_are_checked_before_projection_into_binary_degrees`, `cargo test --locked --offline --lib sample` and `cargo test --locked --offline --test circulars`. Follow the [project checks](../../acceptance.md#commands) and run `npm run verify` from the repository root. Preserve the active reconciliation work and the independent TypeScript probe.

## Vertagt

None.

## Stand

Accepted on 2026-12-20. Round 1 closed without blockers. The issue gate folder contains the baseline `ownership-base/`, the review snapshot `ownership-r1/` and the resolution of N1 in `ownership-findings-r1.md`. The trigger test now checks all six publication results. The [register](../../../PROJECT_PLAN.md#task-register) owns status.

The two library unwraps were guarded by decimal syntax and scope size. The mantissa and sole event are now selected explicitly. The marker set borrows normalized IDs. Claims serialize the reading before moving the event target. Browser projections borrow unchanged instrument labels. Controls reuse one schedule for each pair of alternatives and reverse the A6 schedule after producing the forward views.

The extra history row still needs a separate owned request. Published receipts, digests and evidence links need independent keys. The two-pass eligibility filter only copies an iterator. The JSON reader retains its independent set of keys to reject duplicates while accumulating ordered fields. The compile-fail example and deliberate test assertions still exercise their original contracts. Reconciliation internals remain out of scope.

The first extraction assertion missed the WXT instrument claim. The grammar confirms its place before the trigger ID. The corrected test and scope cases passed against the original code. After changes, the three targeted commands above passed 1, 3 and 12 tests. The generated browser controls matched the original bytes. An isolated Scratch probe checked normal cleanup, creation failure, cleanup failure and preservation of an earlier panic. Cargo fmt, Clippy, npm run lint and the A1 probe passed.

On the isolated working tree at `41c6fba` with the reconciliation-r1 inputs, `npm run verify` passed 62 regular Rust tests, a compile-fail example, two local ZTF checks, 65 Vitest tests, 13 Playwright tests and the Rust browser and workspace checks at both sizes. See `ownership-verify.log`. The same eight Rust file changes applied before and after the reconciliation work without altering its delta (`compare-16-final.log`). Later concurrent changes are outside that verification.

### Test follow-up

The new test scope includes Rust integration tests, the SQLite and ZTF unit tests and the consumer of the shared browser controls. Use the pre-reconciliation tree through ISSUE-0011 plus the ownership changes above. The review baseline is `tests-base/` and the stable round 1 snapshot is `tests-r1/`. Round 1 closed without blockers. M1 (medium) was resolved in the test harness. See the issue gate log tests-findings-r1.md. The release branch excludes ongoing ISSUE-0016 work and all local image packages.

The follow-up inventory counts direct calls in the Rust test and helper files on this branch. Clones fell from 79 to 37 and unwraps from 480 to 78. All 55 original test names remain. One regression test covers the double failure. The compile-fail example, control executable and later reconciliation tests are outside those totals.

- `tests/browser.rs` borrows earlier detections and compares the original and revised payload bytes. `tests/browser/prefixes.rs` retains separate copies to replace and remove future inputs without changing the reference.
- `tests/core.rs` borrows one-item slices. `tests/correlation.rs` moves owned inputs into the CLI and reuses requests when only bytes change. Independent replies, adversarial manifest variants and duplicated payload fields still require distinct owners.
- `tests/sqlite.rs`, `src/adapters/sqlite/tests.rs` and `tests/circulars.rs` propagate fallible setup and database operations. Required fields in expected outputs and fixed test literals still use direct assertions where absence or wrong type is itself a failure. No failure is treated as an empty result.

An initial compile identified missing Result signatures. After correction, `cargo test --locked --offline --tests` passed 53 tests and `cargo test --locked --offline --lib --test browser -- --ignored ztf` passed both local image tests. Cargo fmt, Clippy on all targets with warnings denied and `npm run lint` passed. The browser control generator produced byte-identical JSON. A second failure during cleanup could hide an earlier returned error. The database test harness records the result before the directory guard drops. A cleanup error alone still fails the test. The regression forces both errors by removing only its own empty directory. After the fix, the three affected suites passed 31 regular tests. A separate probe verified normal cleanup, failure on cleanup alone and preservation of the original panic. The independent TypeScript position probe returned the 10 arcsec FXT search.

The final isolated check used `npm ci --offline --no-fund --no-audit` with strict install scripts enabled, then `npm run verify` on the tree in `tests-reviewed/`. It passed 54 regular Rust tests, one compile-fail example, two local ZTF tests, 65 Vitest tests, 13 Playwright tests, 132 cold replay views and the browser and workspace checks at both viewport sizes. The cleanup regression deliberately reports the second failure on stderr. No required check was skipped. The input manifest was unchanged. See `tests-verify.log`.

The [clean Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50645229622) passed on `b51169a`. The register now records the explicit acceptance. This closure changes documentation only. The original checks and their limits are recorded above.
