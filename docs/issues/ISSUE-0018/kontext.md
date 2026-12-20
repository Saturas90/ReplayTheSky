# ISSUE-0018 · Find events and review changes

## Anchors

- PROJECT_PLAN.md:64–84 and accepted [0009](../ISSUE-0009/kontext.md#stand) and [0017](../ISSUE-0017/kontext.md#stand). The frozen demonstration has a sky map, search and a cursor. The persistent workspace has real revision membership, events and direct decision evidence.
- [Events, navigation and access](../../sky-map-and-replay.md#one-view-at-a-time) lines 15–31, 45–51. Search names and aliases, filter UTC interval, instrument and status after eligibility. Preserve the selected case, time, map relationship, counts, unmapped reasons and keyboard access. Store deliberate filters in the view URL. Back and reload must work.
- [UI2 and TIME1](../../acceptance.md#browser-and-map) lines 118–126. Show new, changed and withdrawn items only when eligible. Acknowledgement is explicit. No later summary on rewind. [View and Q1](../../architecture.md#q1--open-an-event-at-a-cutoff) lines 66, 82–108, 116–120. Never infer identity from an object name or group. Filter the display after assessment. Use current verified evidence only and preserve earlier decisions.
- crates/replay-evidence/src/core/assessment/mod.rs:79 and lineage.rs:9, src/core/reconciliation.rs:57, src/adapters/sqlite/sync/assessment.rs:36. Reuse assessed_cases over pinned receipts. examples/workspace.rs:62 and src/web/workspace.ts:870 load scoped data and preserve earlier pins. src/web/main.ts:427 uses eligible search in the demonstration.

## Units

1. Rust event index, query and revision comparison over assessed evidence. Use the local received chronology for report events. Store a durable explicit visit in the workspace database. Compare the latest report publication with a verified earlier report publication, independently of display filters. Optional Fink selections keep their own search scope and never silently enter a report-only comparison. Withhold later visit state on historical or separately scoped reads.
2. Connect the protected workspace, explicit acknowledgement, accessible results and changes, eligible sky positions and selection. Preserve exact links, time and focus, including list access without a map.
3. Apply the event filters to the existing frozen demonstration and its sky navigation. Respect the replay cursor, filters in links, Back, aliases and missing coordinates. Saved favourites remain distinct from the workspace visit. Cross-view clock changes belong to ISSUE-0019.

## Verification

Run cargo test --locked --offline on targeted suites, cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, npm run lint and targeted browser checks at 1280×800 and 390×844. Use disposable data, no network and bounded waits. Run npm run verify on the integrated issue.

## Event index

Rust now filters eligible cases and compares unfiltered publications. Explicit acknowledgement checks the current revision and membership. Pinned reads never load visits. Rounds 1–3 addressed transient proposals, missing memberships, replacements, competing editions and historical names. Two authorized extra rounds closed E4 and E7–E9. The last medium E10 was corrected locally. Migration 004 checks the ordered published reports and saved cutoff. Schema 3 cannot independently prove identical retries that left both unchanged. The new receipts have separate witnesses. Regressions failed first, including a false block on an intact intermediate pin. After the last fix, cargo test --locked --offline on SQLite, events and a Fink pin passed 32 tests. Format, Clippy and lint passed. Initial Cargo invocation outside the crate was retried there.

## Local workspace

The browser now searches the Rust event index, shows an eligible sky and unmapped list and offers an explicit visit acknowledgement on the latest report scope. Opening a case or changing the display preserves the selected publication. Full pins reject damaged evaluations. Lookup links preserve their own clock. Moving to a different evidence scope clears sensitive filters. Initial HTTP 404, a corrupted full pin returning 200, a lost Fink cutoff and a lost keyboard focus all reproduced before fixes. Three review rounds closed W1 to W9. W10 was corrected after the last round. npm run build, npm run lint and node scripts/rust-ui.mjs workspace-tests passed 13 scenarios including desktop and phone layouts. The last Rust change passed 11 event tests, formatting and Clippy.

## Frozen replay

The Rust view supplies instrument names and first eligible receipts. The catalogue filters only assessed, visible data. Search and map share filters, deliberate selection and navigation. Synthetic delivery stays labelled. A miss is linked without the searched name. Three reviews covered D1 to D9. The final D10 correction restores Escape to a visible map. Earlier failures included stale field scales and markers, a later milestone surviving a collapsed timeline, lost filters on reload and inaccessible focus. A test module path and a TypeScript test error were corrected. The final targeted Playwright run passed 10 tests after two failed first. Four earlier navigation and playback scenarios, a Rust browser test, build, format, Clippy and lint passed.

## Deferred

None.

## Stand

Accepted on 482c53f plus this issue. All three units reviewed and corrected. npm run verify passed with Node 26.5.0 and npm 11.17.0. The run covered formatting, lint, type checks, 162 regular Rust tests, one compile-fail example, two separately run local ZTF tests, 65 Vitest tests, build, 24 Playwright tests, 132 TIME1 cold schedules, the remaining browser checks and 13 workspace scenarios. The local package stayed private. No live service or hosted CI ran. The acceptance-input/ manifest was unchanged after verification. Only this record and the register changed for closure. Next is ISSUE-0021.
