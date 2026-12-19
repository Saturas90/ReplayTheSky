# ISSUE-0007 · Timed whole-sky overview

## Anchors

- PROJECT_PLAN.md:60–64,82–84 and docs/issues/ISSUE-0007.md:11–30. Technical acceptance for 0005 is recorded in its context and the assembly logs. Work on 0006 is independent.
- docs/sky-map-and-replay.md:11–31,43–51 and docs/acceptance.md:115–116,122 · eligible prefix only, angular conventions, overlap and keyboard choices, list equivalence and stable selection.
- crates/replay-evidence/examples/browser/view.rs:425–554 groups reports per case. src/web/overview.ts:5–68 and src/web/atlas.ts:140–260 handle seam copies, selection and the SVG graticule. src/web/main.ts:371–409,483–508 connects the case and list.

## Verification

Run cargo test --locked --offline --test browser in crates/replay-evidence. From the root run npm run verify. Exercise MAP1 and TIME1 in Chromium at 1280 × 800 and 390 × 844. Gate records live under the ignored ISSUE-0007 log directory.

## Limits

Keep the Rust preview and the guided start. Synthetic comparison cases are test inputs, never real alerts. Detailed local-field geometry and playback follow in 0008 and 0009.

## Deferred

None.

## Stand

Accepted under the delegated technical scope. Select Whole sky on the Rust replay, select a symbol or choose Events at the same UTC. No commits or publication. ISSUE-0008 can proceed.

The original seven-case test failed with InvalidFixture. The final eight-case control maps six cases. It includes a missing position, an unsupported frame, three rival solutions and a pair across the seam. Rust checks (360,180), (420.1426,179.1646), (112.52514,16.44232) and both seam sides to 0.001 px, inverse tests to 0.00001 degrees. Chromium verifies the 20 to 10 arcsec refinement, 180 arcsec WXT, rewinds, list parity, pinned links, origins and overlap on both screens. Early checks caught stale rendering on rewind, northward zoom and phone overflow.

Review closed in round 3, snapshots overview-r1 through overview-r3. H1–H4 and M1–M3 resolved with validated fragment reloads, report position ordinals, a rival picker, frame filtering, assessment wording and cold atlas checks. H5, M4 and M5 resolved with an explicit dataset choice, selected cross and ring aligned within 0.5 CSS px and source links for unknown errors. No deferrals. The first full run failed four dialog selectors. Creating the dataset choice only when needed restored compatibility.

On ea6debf with the existing integrated work, the historical Rust and since-removed TypeScript service verification runs passed (accept2 logs). Each ran 66 Vitest and 11 Playwright tests. Rust also passed 23 regular tests, a compile-fail example, two private checks, both local image trios, A6, ID1 and 132 cold TIME1 views including the atlas at 1280 by 800 and 390 by 844. No live sources or new permissions. The synthetic schedules have a single installed dataset per server.
