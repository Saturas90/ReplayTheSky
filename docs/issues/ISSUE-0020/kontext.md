# ISSUE-0020 · Restore and import health

## Anchors

- [Task register](../../../PROJECT_PLAN.md#task-register), [ADR-006](../../architecture.md#adr-006--operations-and-recovery), [DB1](../../acceptance.md#integrity-and-operations), [commands](../../acceptance.md#commands). The pinned clocks in [0019](../ISSUE-0019/kontext.md#stand) and [ownership audit](../ISSUE-0025/kontext.md#stand) passed [Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50765500176) at 1290dea.
- Paths below are relative to crates/replay-evidence. [Storage](../ISSUE-0010/kontext.md#stand) and src/adapters/sqlite/tests.rs:26,402 cover interrupted capture, file publication, extraction, revision switch, migration, GCN intent and earlier views. Reuse those tests. See schema.rs:21,80,103 for the ledger, catalog and independent database checks. Use the [SQLite backup API](https://www.sqlite.org/backup.html) and both [integrity and foreign key checks](https://sqlite.org/pragma.html#pragma_integrity_check).
- Receipts in 001-capture.sql distinguish references from locally retained bytes. See files.rs:7,29, gcn/journal.rs:21, sync/event.rs:13 and sync/001-fink.sql:16. A complete report database alone can lose saved Fink lookups. A manifest that omits an earlier version or a pending local capture must not certify a complete recovery. Never convert retention restrictions into fetches. Keep the separately qualified [Case A packages](../ISSUE-0015/kontext.md#stand) private and distinct from workspace data.
- The [GCN](../ISSUE-0012/kontext.md#stand) and [Fink](../ISSUE-0013/kontext.md#stand) views already separate attempts and success. See src/web/workspace-gcn.ts:156, workspace-fink.ts:554 in the repository root. An incomplete refresh after a success must not reset its age. Verify import state, provenance, scope, limits and warnings without new provider calls.

## Units

1. Offline backup and restore, including the verified recovery drill. Use a paused workspace, a separate backup and a fresh destination. Never switch automatically or overwrite original data. Check real temporary databases, restored pinned views, source anchors, evidence digests, missing or altered files and repeat import. Track schema, software and dataset identity.
2. Check operational import health and representative size, compare image digests within their actual retention boundary, complete the integrated DB1 drill and document scope and limits.

## Verification

Run the focused temporary SQLite tests and relevant browser tests before review. Run the full offline Verify chain for each accepted unit. No live requests, production backups, off-device transfers, automatic rotation or deletion of user data.

### Unit 1

The initial recovery test could not import the missing module. An early Clippy check flagged an allocation used only for comparison. After correction, cargo test --locked --offline --lib adapters::sqlite::tests:: passed 14 tests and cargo test --locked --offline --test recovery --test fink_sync --test sqlite --test events --test gcn_import passed 80. The DB1 controls include interruption before output publication, damaged inputs and historical report and Fink views before reimport and the new publication afterwards. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and npm run lint passed. cargo fetch --locked --offline and cargo build --locked --offline --bin recovery succeeded. The binary printed its usage with --help. See the [operator guide](../../recovery.md).

Round 1 matched restore-r1/. R1 through R8 were addressed per restore-r1/findings.md and fix.diff. Five counterchecks failed first. Then 94 Rust tests and quick checks passed. Unix parent synchronization is unexecuted on Windows.

Round 2 confirmed R1 through R8. restore-r2/ matched. R9 through R12 addressed in restore-r2/findings.md and fix.diff. Five counterchecks failed first. Then 94 Rust tests and quick checks passed.

Round 3 confirmed all corrections on restore-r3/ without findings. Offline npm run verify passed with unchanged restore-input/ and all 191 Cargo tests including private checks and doctest, 65 Vitest tests, 31 Playwright tests and the replay and workspace suites. No required check was skipped. [Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50778313439) passed at 03f61e6.

### Unit 2

A file upload and the first verified public capture can have the same digest and distinct receipts. See src/adapters/sqlite/gcn/requests.rs:273,319 and src/web/workspace-gcn.ts:143. A new receipt does not imply a new file. A later unsuccessful request must not advance the last successful action or archive window. Verify summaries, reasons, warning boundaries and saved results against the actual operational records.

The extended GCN browser check first failed on the old counts. After correction, npm run build and node scripts/rust-ui.mjs workspace-tests passed all 13 scenarios, including partial results, a stopped request and unchanged last success at both screen sizes. cargo test --locked --offline --test gcn_import --test fink_sync --test recovery passed 61 tests. A formatting warning was corrected. npm run lint, cargo fmt --check and cargo clippy --locked --offline --all-targets -- -D warnings passed.

The [size and restore drill](../../recovery.md#recorded-synthetic-drill) used a local Rust harness against 03f61e6. SqliteStore::open_synthetic, capture and resume published 1,000 padded local reports together. Ten complete refreshes of one named object carried 10,000 distinct detection IDs. Compare cases at 2026-03-22T04:35:00Z before and after recovery, reopen each saved handle, then reimport report 100000 ten hours later and compare reports. The run passed. Separately, cargo run --locked --offline --quiet --example qualify_ztf and comparison with the previous local output verified both packages and all six preview digests. No network or user workspace was needed.

Round 1 found no blockers. The H1 counterexample first failed when a later repair released an earlier capture in the same action. The summary and request history now distinguish publication pending at receipt from current work. All 13 workspace scenarios and npm run lint passed again.

## Vertagt

None.

## Stand

ISSUE-0020 accepted on 03f61e6 plus the seven files in health-commit/. Review closed at health-r1/ with H1 resolved. The unchanged health-input/ passed offline npm run verify including formatting, Clippy with warnings denied, 191 Cargo tests, 65 Vitest tests, 31 Playwright tests and the replay and workspace suites. All six private previews were checked on both screens. No required check was skipped. No production recovery, off-device rotation or power loss was tested. Next, check hosted Verify and proceed to ISSUE-0022.
