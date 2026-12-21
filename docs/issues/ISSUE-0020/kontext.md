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

## Vertagt

None.

## Stand

Unit 1 accepted on 1290dea plus the recovery changes. Round 3 confirmed all corrections on restore-r3/ without findings. Offline npm run verify passed with unchanged restore-input/ and all 191 Cargo tests including private checks and doctest, 65 Vitest tests, 31 Playwright tests and the replay and workspace suites. No required check was skipped. Continue with the import health and integrated drill evidence in unit 2.
