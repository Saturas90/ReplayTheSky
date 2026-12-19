# ISSUE-0017 · Reassess alternatives, conflict and lineage

## Anchors

- PROJECT_PLAN.md:65–85. [0013](../ISSUE-0013/kontext.md#stand) provides versioned Fink snapshots and individual rows. [0016](../ISSUE-0016/kontext.md#stand) resolves report versions and direct discussions. Both are accepted.
- [C07–C18](../../acceptance.md#case-c) lines 96–107. One ZTF object can be a candidate in separate episodes. A–B and B–C cannot produce A–C. A withdrawal removes just its own support. An unverified image is never a substitute.
- [Point-1](../../event-correlation.md#deterministic-evaluation) lines 10–16, 22–39, 43–70. Eligible prefix first, simultaneous facts batched. Keep both sides of a conflict, preserve tied alternatives and give reasons for each change. Distinguish reported claims, geometry, attachment and physical identity.
- [M2, ADR-005, Q1 and Q2](../../architecture.md#m2--version-and-identity-rules) lines 82–112. Stable scoped identities, append-only historical versions and evidenced lineage effective at the decision. No silent redirect from a former identity. [Navigation](../../sky-map-and-replay.md#one-view-at-a-time) lines 25–31.
- crates/replay-evidence/src/core/reconciliation.rs:95–150,385–457 and src/adapters/circulars/reconciliation.rs:15–125. Reuse version ordering and direct pairings. src/app/sync.rs:140–192 and src/adapters/sqlite/sync/mod.rs:40–120. Only use explicit, verified Fink data for the exact eligible scope. The previous report-only publication and saved lookups must remain intact.

## Units

1. Bounded Rust assessment over pinned eligible inputs, versions, explicit withdrawals, alternatives, reasons and deterministic split, merge and reversal history. Expose a reusable read API over real stored evidence. Prove behavior on disposable SQLite databases and synthetic controls.
2. Connect historical and active assessments, supporting and opposing sources and eligible successor navigation to the local workspace. Use the same IDs in both sizes and preserve Back and pinned links. No implied network operation.

## Verification

Run cargo test --locked --offline on targeted suites, cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, npm run lint and targeted workspace tests. Run npm run verify on the integrated issue. Use synthetic offline controls for all provider interactions. Real image qualification, event filters and all-view time switching are separate issues.

## Assessment

SqliteStore::assessed_cases in src/adapters/sqlite/sync/assessment.rs:36 reads a pinned report revision and optional exact lookup. See src/adapters/circulars/assessment.rs:28 and src/core/assessment for explicit claims, source anchors, scoped events and the decision timeline. Point-1 remains retrospective. No verified live JD, physical confirmation or complete survey coverage is assumed.

Initial counterexamples exposed missing support for replaying a decision and missing causes on discussion loss and withdrawal reversal. Independent review rounds 1 and 2 found A1–A9. Regression cases failed before fixes to trigger and target conflicts, lineage evidence, canonical receipts, backdated sources, duplicate variants, rival circles, pre-cutoff errors and comparison radii. Round 3 closed all blockers. A10 added rival pair distances and overlap to the bounded output, proved with three circles. The 69 targeted tests passed before A10, then cargo test --locked --offline --test assessment --test fink_sync passed all 36 affected tests from the crate after correcting the initial Cargo working directory. Formatting, Clippy and npm run lint passed. Evidence in assessment-r1/ through assessment-r3/ and afix1–3 logs.

## Workspace

The local server reads pinned assessments. See examples/workspace.rs, src/web/workspace-assessment.ts and workspace-decision.ts. The first browser counterexample failed at the missing event link. Round 1 exposed L1–L4. Tests reproduced the wrong original receipt, missing comparisons at opening, missing claim anchors and lost action focus. The first type check after correction failed and was corrected. Round 2 confirmed all four fixes and concluded without blockers. L5–L9 restored superseded source links, same-lookup conflict evidence, focus on same-fragment Back, keyboard operation and the minimum touch area. Regression checks for conflict links and Back failed before the final fixes.

After both corrections, cargo test --locked --offline --test assessment --test fink_sync passed (36), as did cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, npm run lint, npm run build and node scripts/rust-ui.mjs workspace-tests at 1280×800 and 390×844. Evidence in lineage-r1/, lineage-r2/, lfix1 and lfix2 logs. Chromium used temporary databases and scripted responses.

## Deferred

None.

## Stand

Accepted on d149165 plus the integrated issue. Both reviews closed with no open findings. The complete npm run verify passed without changing the saved inputs in acceptance-input/. It ran 117 ordinary Rust tests, one compile-fail example, both separately enabled local ZTF tests, 65 Vitest tests, 13 Playwright tests, 132 TIME1 cold views and the Rust browser and workspace suites at both sizes. No CI workflow was present. The scripted workspace checks covered superseded and disputed rows, refresh, saved results, Back, restart, exact evidence, earlier events and their successors. No provider traffic or new private captures. Explicit narrow claim wording and point-1 limits apply. See [usage](../../ui-demo.md) and [Case C](../../acceptance.md#case-c). Next is ISSUE-0014 to qualify image binding.
