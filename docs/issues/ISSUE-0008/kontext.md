# ISSUE-0008 · Local field and instrument layers

## Anchors

- PROJECT_PLAN.md:62–64,84 and the [overview result](../ISSUE-0007/kontext.md#stand). The linked Local field section is the issue contract.
- docs/sky-map-and-replay.md:53–59, docs/acceptance.md:30–31,72–78,115–117. MAP2, both example offsets, scale and distinct centres.
- src/web/map.ts:201–315,485–555, src/web/projection.ts:12–48, src/web/field.ts:18–73. Field camera, projection and adaptive circle tracing. Tests in tests/browser/replay.spec.ts and crates/replay-evidence/tests/browser/field.mjs.
- Rust crates/replay-evidence/examples/browser/view.rs:147–174,437–554 and crates/replay-evidence/src/core/sky.rs. Only use positions from the current snapshot. Never change the scientific assessment for a layer.

## Verification

Run the Rust field controls, both rendered Chromium sizes, Rust and TypeScript lint and npm run verify. Keep the 0007 WXT centre, TIME1 and earlier journeys working.

## Deferred

None.

## Stand

Accepted under the delegated technical scope. Use Zoom to field, Compare positions and Fit visible layers. Rust supplies eligible origins, refinement links and spherical circle bases. The browser projects and clips the circles under the current viewport. Units can change independently of the geometry.

The Rust layer test initially failed before the array existed, then exposed an incorrect time in the test. The corrected boundary and geometry tests passed. Chromium measured A and B at (0.01476, 2.68236) and (2.816, 2.016) arcsec east and north to 0.01 arcsec and 0.5 CSS px. Checked the inverse, pole reference, twofold zoom, scale, separate 10, 20 and 180 arcsec regions, 360 independent bearings, unchanged case count and rewind.

Review closed in round 3, snapshots field-r1 to field-r3. H1–H2 resolved with gesture invalidation and camera refit after a vanished selection. M1–M5 resolved with scrollable controls, a field legend, visibility-aware fit and room for labels. No deferrals. The first broad run caught a mobile cold canvas mismatch. Delayed local fonts reproduced grid lettering that changed only on repaint. Redrawing on font completion fixed it. The forced-delay cold canvas comparison now passes.

On ea6debf with the shared work, the historical Rust and since-removed TypeScript service verification runs passed (accept2 logs), 70 Vitest and 11 Playwright tests each. Rust also passed 24 regular tests, a compile-fail example, two private checks, 132 cold TIME1 views and both MAP2 sizes. Frozen datasets only, no WCS or overlay on photographs. ISSUE-0009 can proceed.
