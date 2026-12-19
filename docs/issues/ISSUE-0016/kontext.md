# ISSUE-0016 · Multiple instruments and out-of-order versions

## Anchors

- PROJECT_PLAN.md:65–75 and [0011 acceptance](../ISSUE-0011/kontext.md#stand). The durable workspace already imports Circular JSON and displays version-bound claims, with no current-version choice.
- [Case B](../../acceptance.md#case-b) lines 66–80 and [source observations](../../data-sources.md#nasa-general-coordinates-network) lines 13–17. Use the frozen facts, original report and version URLs and independently authored, attributed paraphrases. No raw third-party reports. Label invented controls and delivery times. Do not mix the December and March cases.
- [Correlation](../../event-correlation.md#what-was-knowable) lines 5–29, 33–38, 42–68. A missing-version marker requires independently dated existence. Public and local clocks select different prefixes. Use only a direct, affirmative, contextual pairing for a shared discussion. No physical confirmation.
- [Architecture](../../architecture.md#m2--version-and-identity-rules) lines 64–66, 91–112. Exact tokens and numeric order, immutable receipt history, conflict and unordered states. Evaluate on a pinned eligible subset. No ingestion-order winner.
- crates/replay-evidence/src/adapters/circulars/mod.rs:100–165 and src/adapters/sqlite/mod.rs:519–557, src/core/reports.rs:54–90. Reuse typed claims, spherical geometry and existing search criteria. No change to prior pinned run semantics.

## Units

1. Rust reconciliation and offline Case B. Expose a reusable evaluation over pinned Circulars and an inspectable frozen replay. Exercise B1 through B3, delayed correction, reversal and comparison-only control. Keep the computations independent of the historical IDs. A late v1 cannot replace v2. At 12:30 v2 alone cannot prove prior existence.
2. Connect received-time reconciliation to the workspace. Show current and earlier versions, linked discussion evidence, both instrument positions, distance and limits. Retain the saved source links. Browser controls at both sizes.

## Verification

Run the relevant Cargo tests with --locked --offline, cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and npm run lint. Check the workspace in Chromium, then npm run verify on the integrated issue. Use disposable storage. No live queries. General cross-provider reassessment and all-view time controls remain in 0017 and 0019.

## Reconciliation

Unit 1 passed round 2 on reconciliation-r2/. The original red case was v1 arriving after v2. R1–R4 covered separate evidence anchors during a correction, exact angular boundaries and overlap, unordered editions and historical contexts. Medium remainders after round 2 were reproduced, then fixed at src/core/reconciliation.rs:325–335 with grammar/measurements.rs:166 and src/core/angles.rs:46–59,81–95. Identical anchored passages retain support across editions. The exact declination lower bound rules out a rounded false inclusion. 42 targeted Rust tests passed across reconciliation, circulars, sqlite, core and correlation. Formatting, Clippy, npm run lint and the example passed.

The case_b example prints 13 independent views. The 12:30 gap appears only with a separate publication notice. Version 1 has a distinct source anchor even though its passage matches version 2. Synthetic receipts and amendments stay separate. The supplied archive observation about different groups is undated and appears outside the time views. The two J2000 positions are 3.4630497 arcsec apart. A comparison alone leaves them separate. The fixture labels the normalization assumptions. No physical identification or actual past lookup is inferred.

Use SqliteStore<Circulars>::reconciled_cases in src/adapters/sqlite/mod.rs:560. Report indices and claim indices refer to the current response. src/core/reconciliation.rs:50–116 defines statuses, source references, search work, changes, historical discussions and limit state. Use currentTriggerDiscrepancies for the derived view.

## Received view

Unit 2 passed on display-r1/. The first browser probe failed before version status was exposed. Refined one ambiguous selector. D1–D4 corrected in src/web/workspace.ts:442–544,598–613,229,162–175,317. A failing focus control preceded the fix. Back restores the selected pair, expanded history and initiating link. The view identifies retrospective work, approximate display values and metadata conflicts. 12 reconciliation tests, fmt, Clippy, npm run lint, npm run build and node scripts/rust-ui.mjs workspace-tests passed. Synthetic controls with the Case B positions at 1280 by 800 and 390 by 844 cover late editions, historical sources, withdrawals and the comparison limit. During review, maintenance under ISSUE-0024 touched other files. The drift snapshot and comparison confirmed the display files were unchanged.

## Deferred

None.

## Stand

Accepted for B1–B3 after both reviews closed. npm run verify passed on 41c6fba plus the shared working tree including ISSUE-0024 maintenance. The integrated run (accept-verify.log) passed 65 regular Rust tests, one compile-fail example, two separately run local image cases, 65 Vitest tests, 13 Playwright cases, 132 TIME1 views and both workspace sizes for import, restart, versioned positions and historical evidence. No required check skipped. No live observations, external requests or production store changes. Only the local receipt view is integrated in the workspace. The public and synthetic December examples are independent offline controls.

### Ownership follow-up

The accepted scope remains B1–B3. The starting tree is the published ISSUE-0024 branch at `6299447` plus the accepted ISSUE-0016 files from before lookup work. The baseline is `ownership-base/`, with round 1 closed on `ownership-r1/` without findings. The issue register remains authoritative.

The initial ISSUE-0016 delta added eleven direct clones in production and one in tests. All 58 direct unwraps were in `tests/reconciliation.rs`. A rejected receipt may return an earlier revision, so the import helper checks publication status as well as the revision. The tests propagate time, serialization, replay and storage errors and use the shared fallible database harness.

`src/core/reconciliation.rs` borrows identifiers, instrument names and source spans. The owned work list receives the exact decimal tokens and event strings after the last comparison. Discussion records move into the current or historical list in activation order. A work item owns its instrument label independently of the source claim. Two accepted event names remain independent of their source claims, and a new comparison also needs its own historical value. These are the three remaining direct clones in this delta. An older edition arriving late must never replace a newer one or create duplicate work.

`cargo test --locked --offline --test reconciliation` passed all 12 tests before changes, after the test edits alone and after the implementation. All 13 views from `cargo run --locked --offline --quiet --example case_b` matched the baseline byte for byte. The circulars, sqlite, core and correlation suites passed 32 more tests. Cargo fmt, Clippy on all targets with warnings denied and `npm run lint` passed. `npm run verify` passed on the isolated checkout after `npm ci --offline --no-fund --no-audit` with strict install scripts enabled. See `ownership-verify.log` and the unchanged input manifest in `ownership-verify/`. It covered 66 regular Rust tests, one compile-fail example, two local image tests, 65 Vitest tests, 13 Playwright tests, 132 cold replay views and the workspace version, position and restart checks at both sizes. No required check was skipped. No private inputs are included in the branch.
