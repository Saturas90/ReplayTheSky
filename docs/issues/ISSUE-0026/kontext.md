# ISSUE-0026 · Rust ownership and failure handling

## Scope and anchors

Follow [AGENTS.md](../../../AGENTS.md) and the [register](../../../PROJECT_PLAN.md#task-register). ISSUE-0025 is accepted. Its [record](../ISSUE-0025/kontext.md) describes the previous audit. Apply the updated rules across Rust code, tests, helpers, examples and doctests. Preserve product behavior, policy, schemas and public interfaces.

A multiline search including associated-function syntax covered 101 tracked Rust files. At baseline `29e1ac5` it found 226 direct `unwrap`, 6 `unwrap_err` and 88 `clone` calls. The current counts are 0, 0 and 58 respectively. The remaining clones comprise 39 in the library, one in an example and 18 in tests including inline tests. The inventory also found 41 `unwrap_or`, `unwrap_or_else` or `unwrap_or_default` fallbacks and three `cloned` calls. The crate manifest denies Clippy's `unwrap_used` and `redundant_clone` lints.

Ownership anchors include `src/core/mod.rs` for prefixes and `src/adapters/frozen.rs` for delivery borrowed until selection. `src/core/assessment/lineage.rs` borrows active keys while stored episodes remain independent. Circular grammar borrows temporary tokens. `sqlite/gcn/journal.rs` preserves exact request and validator checks, and `sqlite/sync/event.rs` keeps independent records while borrowing the start. Test failures propagate, including distinct transport setup failures. Remaining ownership groups include detached results, historical IDs, queues and retries, and independent variations or mutated schedules.

Counterexamples include invalid input silently using a default, a negative test passing because setup failed, and a later mutation changing an independently owned historical value. Preserve diagnostic context and failure behavior.

## Verification

The author reports that `cargo fmt --check`, `cargo clippy --locked --offline --all-targets -- -D warnings` and `npm run lint` passed. Rust 1.100.1 stable has the same build as CI. The default local installation of the pinned toolchain lacked Clippy and Rustfmt.

`cargo test --locked --offline --lib` with the assessment, browser, circulars, core, correlation, events, fink, gcn_archive, gcn_import, sqlite and time test targets passed 139 tests. Separate runs of `--test fink_sync` passed 33, `--doc` passed one, `--lib --test browser -- --ignored ztf` passed two, and `--test browser -- --ignored irsa` passed one. An earlier data run passed 109 including recovery, overlapping these runs.

Intermediate lifetime, error conversion and needless borrow errors were fixed before successful reruns. A transient Windows formatting lock resolved on retry. Round 1 had no blockers or medium findings. R1-01 now takes ownership of already owned GCN tokens after validation. R1-02 compares the cleanup error directly. After these corrections, `cargo test --locked --offline --test gcn_archive --test gcn_import --test sqlite` passed 39 tests, and format and Clippy checks passed.

Final offline `npm run verify` exited successfully on the unchanged `verify-input/` snapshot of all 37 files before this documentation update. It used Node 26.15.1, npm 11.21.3 and pinned Rust 1.100.1 MSVC with Clippy and Rustfmt from the local CI cache. It passed 191 Cargo tests including three private checks and the doctest, 65 Vitest tests and 31 Playwright tests. Browser and workspace suites covered 132 TIME1 schedules and six IRSA images in both sizes. No required checks were skipped. No live providers or hosted run were used. Gate evidence is in `.gate-logs/ISSUE-0026`, including the round 1 snapshot.

## Vertagt

None.

## Stand

ISSUE-0026 received technical acceptance on 29e1ac5 plus the verified working changes. Round 1 closed without blockers. The rust-r1/ snapshot, findings.md and fix.diff record both low findings and their resolution. The pre-commit comparison against verify-input/ confirmed the same HEAD and all 37 paths. Only this record and the register changed after offline verification. All checked inputs are unchanged. No findings remain. Next, scope a conditional C experiment.
