# ISSUE-0010 · Durable SQLite capture and publication

## Anchors

- PROJECT_PLAN.md:7,65,84,102 and [0005 acceptance](../ISSUE-0005/kontext.md#stand). Current-rust and 0009 acceptance logs include both ZTF trios and all 132 cold TIME1 views. Rust owns the repository and replay. The legacy node:sqlite reference in ADR-004 predates the Rust decision in ADR-001.
- docs/architecture.md:26–38,62–104,110–120. Application port and adapter, exact identity and provenance, strict SQLite tables and foreign keys, durable input before publication, short transactions, immutable revisions and idempotent restart.
- docs/acceptance.md:7–22,105–111,122–128. ID1 at the SQL boundary and DB1 crash paths with actual files. The full operational restore drill belongs to 0020. User-facing import is 0011.
- crates/replay-evidence/src/core/mod.rs:18–109 defines Delivery, Request and the eligible prefix. src/adapters/mod.rs and src/core/correlation.rs decode and evaluate frozen schedules. Preserve the existing gates and demo.

## Verification

Run cargo test --locked --offline on targeted SQLite cases and run cargo fmt --check and cargo clippy --locked --offline --all-targets -- -D warnings in the crate. Run npm run lint and npm run verify from the root. Use disposable databases only. Keep failures and evidence under the ignored ISSUE-0010 gate directory.

## Deferred

None.

## Stand

Accepted for storage and the DB1 crash paths. The Rust Repository port uses SqliteStore with one immutable pipeline profile per store. Each capture has its own operation key. Resume finishes committed pending work. A revision pins the exact inputs, with an inclusive received cutoff for reads. The publication run describes the complete revision only. Use read and re-evaluate for earlier views. Reference-only receipts retain no bytes. The local file store uses verified SHA-256 names. Applied two numbered migrations with a checked ledger and checked schema.

The first test lacked a storage implementation. A migration name conflict, doubled searches from wrapper differences and a lost file during evaluation were reproduced and fixed. Approval followed three critical review rounds on storage-r1 to storage-r3. R1-01 through R1-05 resolved by rolling back invalid facts independently, sharing report attribution, preserving original number tokens, normalizing catalog line endings and keeping sources for uncomputable separations. R2-01 resolved by limiting derived work before materialization. Frozen evaluation budgets are 65,536 terms and 65,536 evidence links with a 16 MiB output budget. Oversized new work is rejected as a batch and the old revision remains visible. Scaled fan-out tests avoided a deliberate 2 GiB allocation.

On ea6debf plus the shared work, cargo test --locked --offline --lib adapters::sqlite and cargo test --locked --offline --test sqlite --test correlation passed 9 module, 6 integration and 7 correlation cases. Real child-process interruptions cover file publication, capture, extraction, before revision switch and mid-migration. Reopen, resume twice, upgrade, checksum/catalog drift, ID1, missing and corrupt files, earlier prefixes and stale evaluation were checked. These are process crashes, not a power-loss simulation.

npm run verify passed (accept-verify.log), including format, Clippy, TypeScript lint and checks, 41 regular Rust tests, one compile-fail example, two local image checks, 65 Vitest, 13 Playwright and both Rust Chromium sizes with 132 TIME1 cold views. No required check skipped. No production database touched. The operational backup and restore drill remains under 0020. User-facing import follows in 0011.
