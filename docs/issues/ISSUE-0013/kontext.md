# ISSUE-0013 · Explicit Fink refresh and exact ZTF histories

## Anchors

- PROJECT_PLAN.md:65–84. Prerequisite [0011](../ISSUE-0011/kontext.md#stand) accepted. Use [0016](../ISSUE-0016/kontext.md#received-view) for current reports and eligible work.
- [Acceptance](../../acceptance.md) lines 55, 99, 109–115 and 128–130. ID1, C10 and DATA1. An empty 04:35 cone must not suppress a new 08:00 lookup. No 44084 required. A missing page keeps a match open. A second matching detection makes it ambiguous.
- [Fink](../../data-sources.md#fink-science-portal-and-ztf) lines 45–64, 74–79. [Cone](https://doc.ztf.fink-broker.org/services/search/conesearch/) in arcseconds and [object history](https://doc.ztf.fink-broker.org/services/search/objectid/) with i:objectId. Exact ID tokens, no cone row as historical measurement, quarantine and lineage. Live JD scale and coverage unverified. Preserve signs and quality without interpreting them. Separate synthetic transport from real observations.
- [Correlation](../../event-correlation.md#search-and-attachment) lines 10–16 and 32–39. [Storage and input safety](../../architecture.md#adr-005--publish-only-complete-revisions) lines 82–120. Select eligible reports first. User actions initiate network access. No reads, tests or startup may fetch live data.
- crates/replay-evidence/src/core/reconciliation.rs:50–116, src/adapters/sqlite/mod.rs:560, src/core/correlation.rs:341–410 and src/adapters/mod.rs:36–70. Keep the existing fixture pipeline isolated. The workspace serves pinned Circulars and has no provider calls yet.

## Units

1. Rust plans from current reports, exact raw Fink decoding and bounded scientific interpretation with controlled availability, coverage and identity. Verify independent named and cone origins and ambiguity using synthetic controls.
2. Durable refresh and retry with pinned receipt evidence, per-request outcomes and cursor recovery. Exercise the empty then populated cone, page completion, retries and restart using a scripted transport.
3. Fixed-provider HTTPS transport, explicit local Refresh and results through the protected workspace, exact ID selection and source links. Browser checks at 1280 by 800 and 390 by 844.

## Verification

Run cargo test --locked --offline on the relevant targets, cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, npm run lint and targeted workspace tests. Run npm run verify on the integrated issue. Use temporary databases. No provider payloads committed or live probe in acceptance. General relation lineage is 0017 and verified image retrieval is 0014–0015.

## Lookup evidence

Unit 1 passed round 1 on lookup-r1/. Raw field and photometry controls were red before changes. cargo test --locked --offline --test fink --test circulars --test correlation --test core --test reconciliation passed 45 cases before final corrections. All three residuals reproduced, then nine Fink tests, fmt, Clippy and npm run lint passed. Separate changes to test helpers under ISSUE-0024 were preserved. F1 at src/core/lookup/evaluate.rs:98–102 exposes pendingFollowups if a history arrived before the cone. F2 at :184–193 compares quality decimals by value. F3 in src/core/lookup.rs:122–150 rejects duplicate keys in synthetic time evidence.

Use adapters::fink::plan on a pinned Reconciled and one report hash. Plan::evaluate schedules cones before histories and accepts only one refresh and mode with contiguous pages. fink::decode validates raw arrays and binds them to the work item. See tests/fink.rs for fixtures.

## Persistent refresh

Unit 2 passed focused review on sync-r4/. Earlier rounds addressed S1–S9 across receipt ordering, page budgets, pointer integrity, validators, conflict witnesses, independent follow-ups and retry throttling. Initial red controls preceded 69 targeted tests. One extension with a fresh Astra/xhigh author applied the agreed decision. Keep every valid page inside the ingestion limit. At the separate assessment cap, withhold positive conclusions on unchecked evidence. S10 at sync/receipts.rs:248–256 and S11 at app/sync.rs:158–160,341–357 had two red controls, then 29 passing tests plus two extended cases. The initial Cargo call outside the crate found no manifest. Formatting, Clippy and npm run lint passed. The new supplemental Fink schema is independent of the Circular database. No migration from interim test-only Fink schemas.

SqliteStore<Circulars>::fink(revision, report_sha256, mode) returns a scoped handle. Release the Circular store lock before refresh or retry. Snapshots have separate immutable handles. A read does not fetch. See src/app/sync.rs for the transport, validator, outcome and snapshot types. A limited assessment cannot establish accepted or repeated counts.

## Workspace and HTTPS

Unit 3 passed review on refresh-r2/. At refresh-r1/ R1–R4 identified earlier row selection, pagination, a newer provider deadline and browser history. The final R2 and R5 corrections at fink/https.rs:254 and workspace-fink.ts:559–581 with workspace.ts:627 prevent reuse of a 304 with a continuation and keep the age warning current. Red controls preceded each fix. An initial missing transport, test timestamp type, shell glob and missing event in a synthetic control were corrected. The last targeted checks passed 35 Rust cases (6 HTTPS, 9 Fink, 20 sync), formatting, Clippy, npm run lint, npm run build and node scripts/rust-ui.mjs workspace-tests at both sizes. Inspected saved desktop and mobile results. No live query. The HTTPS path supports only public IPv4. An explicit continuation is an incomplete result. A successful request alone cannot establish survey coverage.

## Deferred

None.

## Stand

Accepted after all three reviews closed. npm run verify passed on 1e1e929 plus this change. The input manifest matched after the run. Formatting, Clippy, TypeScript checks, 101 regular Rust tests, one compile-fail example, two separately run local image cases, 65 Vitest tests, 13 Playwright cases, 132 TIME1 views and the workspace checks passed. Both sizes covered Refresh, Retry, the two adjacent long IDs, earlier evidence, import and restart. No required check skipped. No configured CI workflow. Live Fink availability, JD scale and survey completeness remain unverified. Only the deliberate local actions can send provider requests. User data and gate artifacts are excluded.
