# ISSUE-0025 · Rust ownership and error handling

## Scope and anchors

Follow [AGENTS.md](../../../AGENTS.md), the [register](../../../PROJECT_PLAN.md#task-register), and the [prior maintenance record](../ISSUE-0024/kontext.md). Preserve its acceptance. The [workspace release](../ISSUE-0019/kontext.md#stand) passed [clean Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50756774629) at a164921. Audit all tracked Rust files, including examples, inline tests, test helpers and compile-fail examples. No data, public behavior, wire format, policy or schema changes.

At a164921, the multiline scan and independent classification of all 97 Rust files found 55 direct clone calls in the library, one in an example and 44 in tests. All 270 direct unwrap calls were in tests (269) or the compile-fail example (one). No associated-function forms were found. Classify decisions by ownership or failure boundary. Preserve failures and useful diagnostics. Copies needed by independent values and deliberate assertions can remain.

Paths below are relative to crates/replay-evidence. Check src/adapters/json.rs:22 for duplicate key handling, src/adapters/frozen.rs:175 for repeated evidence, src/core/events.rs:253,278 for repeated keys, src/core/assessment/lineage.rs:143,198 for historical membership, and src/adapters/sqlite/sync/assessment.rs:111 for lookup witnesses. A moved or reused value must never alter another historical result. Identical event names can refer to different lifetimes. Detached receipts and sealed publications must retain their exact prior meaning. A decoded duplicate key must still fail even if escaped.

## Verification

Run the focused tests that cover affected behavior, quick checks and the complete offline npm run verify chain. Retain the before and after inventories in the issue gate folder. Recheck all classifications after edits. Record the reasons for material copies, actual test evidence and limits.

The post-edit inventory covers the same 97 files and records 49 direct clone calls in the library, one in an example and 38 in tests. It records 224 test unwrap calls and one compile-fail unwrap. Runtime allocation counts were not measured.

The audit compared ownership at each boundary with the current diff. In `src/adapters/json.rs:22`, decoded keys are borrowed after collection, preserving field order and rejecting duplicates. `src/adapters/frozen.rs:175` borrows operation IDs during deduplication and copies distinct output links. Full receipts still own their inputs. `src/core/assessment/lineage.rs:143` moves active keys while retaining previous episode indices. New events still own their historical membership. `src/core/events.rs:253` maintains independent row and index sets, and `src/adapters/sqlite/sync/assessment.rs:111` borrows transient witness keys. Independent requests, historical changes and returned evidence retain owned values where their lifetimes or later mutations differ.

Fallible test setup now propagates errors where appropriate. `tests/support/database.rs:9` preserves the first returned error through cleanup. Deliberate unwraps remain assertions for fixed fixtures, required fields and successful controls. In negative transport tests, a broken mock must fail immediately to avoid a false positive. The byte-only API compile-fail example intentionally retains its unwrap.

The author's focused offline run passed 133 tests, with three private checks ignored and the archive loader excluded. The doc test passed. Separately, `cargo test --locked --offline` with the browser archive filter passed one test, `--lib --test browser -- --ignored ztf` passed two, and `--test browser -- --ignored irsa` passed one. These local runs cover the previously omitted controls. Rust format check, Clippy and root lint passed in the author's run. No live requests were made.

Round 1 confirmed the baseline and initial post-edit inventories. After the corrections, all 97 files were counted again. The final library total reflects the shared retry path. In src/adapters/circulars/decode.rs:23 the reader now borrows the request and its bytes. In circulars/grammar/mod.rs:331 the parser moves the subject into a denial while a positive reading can still need an independent copy. In sqlite/gcn/schedule.rs:93 a retry moves its existing queued request to the back, preserving the order of the other jobs. Only a missing request needs an independent copy.

The 25 GCN import tests passed before those corrections. A local API probe rejected an unstable deque operation. The implementation uses stable removal and retention. After the corrections, cargo test --locked --offline with --lib and the circulars, gcn_import, gcn_archive, assessment, events, reconciliation and fink targets passed 111 tests. One private ZTF test was reserved for integrated verification. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and npm run lint passed.

## Vertagt

None.

## Stand

ISSUE-0025 accepted on a164921 plus the audited changes. Round 1 closed without blockers. The rust-r1/ manifest matched. All three corrections are documented in rust-r1/findings.md and fix.diff. Offline npm run verify passed with unchanged rust-input/. All 186 Cargo tests including private checks and the compile-fail example, 65 Vitest tests, 31 Playwright tests and both browser harnesses passed. TIME1 covered 132 cold views. All six IRSA images were verified on desktop and mobile. No required check was skipped. Continue with ISSUE-0020.
