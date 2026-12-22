# ISSUE-0028 · Exact receipt evidence

## Scope and anchors

[Register](../../../PROJECT_PLAN.md#task-register) line 96. [ISSUE-0027](../ISSUE-0027/kontext.md#stand) passed on 58b7e29. Apply the [frozen protocol](../ISSUE-0027/protocol.md), [strict clocks](../../event-correlation.md#what-was-knowable), [version identity](../../architecture.md#m2--version-and-identity-rules), [pinned reads](../../architecture.md#q1--open-an-event-at-a-cutoff), [sources](../../data-sources.md) and [B2](../../acceptance.md#case-b).

Counterexample. The same text in 46458 v1 and v2 cannot give v2 the release or receipt of v1. A response for another query cannot date an unanswered search. A later receipt cannot change an earlier prefix.

One offline Rust unit. Use the existing durable capture records and expose attributable, exact-edition evidence to the frozen comparison. Separate release, public capture and local receipt from measurement and processing. Keep absent evidence unknown. Pin the revision, request scope and cutoff. No live access, gap reporting, new automated ingestion or prospective scoring.

In crates/replay-evidence/src see core/lead.rs:17, core/reports.rs:85, core/time.rs:125, app/mod.rs:85, adapters/sqlite/mod.rs:605, events.rs:78, gcn/journal.rs:174 and sync/assessment.rs:47. The existing receipt and lookup journals already record local UTC and raw response digests.

The [SQLite adapter](../../../crates/replay-evidence/src/adapters/sqlite/evidence.rs) exposes `receipt_evidence` for a pinned revision, inclusive cutoff and selected saved lookups. `ReceiptEvidence::lead` consumes adjudicated mentions and proposals keyed by canonical edition digests and sealed response handles. It separates release, public capture and local receipt. A file or selected import alone does not establish a public capture. Partial lookup pages can support returned rows while coverage remains incomplete. A later handle is unavailable at an earlier cutoff. See `tests/gcn_import.rs` and `tests/fink_sync.rs` for edition and lookup counterexamples.

## Verification

The focused run `cargo test --manifest-path crates/replay-evidence/Cargo.toml --locked --offline --target-dir .local/rust-test-target --test gcn_import --test fink_sync --test lead --test circulars --test events --test assessment --lib` passed 122 tests. This run omitted one private ZTF test reserved for full verification. `red-gcn.log` recorded E0599 for the missing method. `red-partial.log` exposed overly narrow partial-response filtering, subsequently corrected. The quick checks passed with `cargo fmt --check`, `cargo clippy --locked --offline --all-targets -- -D warnings` and root `npm run lint`. The final offline chain is `npm run verify` under the Windows CI toolchain. Check register transitions and local documentation links separately.

## Review corrections

The first independent review identified two failures. Both were reproduced before correction. R1 separated adjudication of a verified later mention from the visible replay. The comparison ignores a publication proven to start after the horizon. An undated or missing reference still censors the result. The later edition cannot supply an earlier proposal. R2 kept a damaged future GCN attempt from invalidating the first verified capture of the same publication. The 122 focused tests and quick checks then passed.

Round 2 confirmed R1 and found the remaining R2 case with a damaged origin digest. This also failed before correction. For the same public edition, independent identity, request and receipt checks now precede exclusion of a later duplicate. The first receipt remains readable at 01:00 and the damaged second one fails at 02:00. The same Cargo command with `--lib --test gcn_import --test lead --test circulars --test events` passed 82 tests with one private test reserved for full verification. Quick checks passed. Round 3 closed R2 without further findings.

## Acceptance

The full offline `npm run verify` passed on 58b7e29 plus the 14 files in `verify-input/`. The snapshot matched before and after the run. Node 26.15.1, npm 11.21.3 with strict script policy, Rust 1.100.1 MSVC and the installed Chromium matched the local Windows verification setup. `npm ls --depth=0` and `cargo fetch --locked --offline` passed with the existing locked dependencies.

All 196 Rust tests passed, including the three separately enabled private ZTF and IRSA checks and the doctest. The run also passed 65 Vitest tests, 31 Playwright tests, both browser and workspace suites, 132 cold TIME1 schedules and six IRSA previews at each viewport. No required check was skipped. No live provider was queried. These controls demonstrate reproducibility on frozen and scripted inputs. They do not measure an astronomical lead or establish coverage of missing data.

## Vertagt

None.

## Stand

ISSUE-0028 technically accepted on 58b7e29 plus the verified changes. Round 3 closed on `receipt-r3/` with no open findings. See each round’s `findings.md`, the first two rounds’ `fixes.md` and `fix.diff`, and `verify.log`. Only the register and this record changed after verification. Final pre-commit snapshot in `commit-r3/`. Next, ISSUE-0029 covers capture gaps and failures.
