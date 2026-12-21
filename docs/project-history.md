# Project history

On 2026-12-19 the Rust preview gained local ZTF image trios and the shared UI with rewind and focus corrections. See [UI demo](ui-demo.md) for checks and limits.

On 2026-12-18 a cross-issue local UI prototype passed its verification and image-free browser checks, with one intentional image-dependent skip. This historical result does not change issue acceptance or the register.

On 2026-12-19, work started on the approved [ISSUE-0001 implementation plan](issues/ISSUE-0001/implementation-plan.md). The isolated TypeScript baseline at `384579f` passed `npm ci` and `npm run check` with 13 tests. This baseline predates the probe.

On 2026-12-19, all five units of ISSUE-0001 passed independent review and the project checks. On the final CLI change against `b1f422a`, `npm ci` succeeded and `npm run probe -- fixtures/a/position.json` returned the four A1 fields for GCN/44075/FXT at (149.9287°, 0.4177°) with a 10″ radius. Both `npm test -- tests/core` and `npm run check` passed all 64 tests. The [implementation record](issues/ISSUE-0001/implementation-plan.md#implementation-record) includes failures, corrections and limits. Human acceptance of `c5ea619` was recorded on 2026-12-19. See the [closure summary](issues/ISSUE-0001/summary.md). This made ISSUE-0002 eligible for implementation.

**Delivery A · Technical acceptance, 2026-12-19.** Verified locally on ea6debf plus the Rust integration. See [checks and limits](ui-demo.md#tests).

- [0002](issues/ISSUE-0002/kontext.md#stand) preserves exact IDs and reveals the 10″ refinement at 04:35 UTC.
- [0003](issues/ISSUE-0003/kontext.md#stand) finds a candidate at 2.6824″. Report support leaves physical identity open.
- [0004](issues/ISSUE-0004/kontext.md#stand) opens at 04:34 with `npm run demo:rust:pilot`. Both layouts passed rewind and reload.
- [0005](issues/ISSUE-0005/kontext.md#stand) shows a 2.075455 mag difference and exposure-specific image states.

**Delivery B · [Map and replay](sky-map-and-replay.md#using-the-frozen-demo).**

- [0007](issues/ISSUE-0007/kontext.md#stand) synchronizes the Rust snapshot, map and list.
- [0008](issues/ISSUE-0008/kontext.md#stand) adds local fields, circles and angular scales.
- [0009](issues/ISSUE-0009/kontext.md#stand) separates clocks and restores views on Back.
- [0010](issues/ISSUE-0010/kontext.md#stand) publishes verified SQLite revisions and resumes interrupted work.
- [0011](issues/ISSUE-0011/kontext.md#stand) opens pinned Circulars and passages.
- [0016](issues/ISSUE-0016/kontext.md#stand) reconciles versions and positions.
- [0013](issues/ISSUE-0013/kontext.md#stand) adds explicit Fink refresh and exact ZTF histories.
- [0017](issues/ISSUE-0017/kontext.md#stand) tracks alternatives, withdrawals and event history.
- [0012](issues/ISSUE-0012/kontext.md#stand) imports GCN numbers and archive windows.
- [0018](issues/ISSUE-0018/kontext.md#stand) adds event filters and local visit changes.
- [0021](issues/ISSUE-0021/kontext.md#stand) verifies clean CI on Windows.
- [0014](issues/ISSUE-0014/kontext.md#stand) verifies both IRSA trios.
- [0015](issues/ISSUE-0015/kontext.md#stand) displays the six private cutouts with provenance and synthetic delivery in `npm run demo:rust:irsa`.


## Sequence and ownership

Start at 0001 and follow the A chain through 0005. For one session at a time, take the highest priority ready task. Give the map branch 0007–0009 first preference among equal choices, then prefer the longer unfinished chain to the release. Use the lowest ID for remaining ties. The integration path through 0010 → 0011 → 0016 and 0013 → 0017 joins the map in 0018. Real images via 0014–0015 and archive sync via 0012 must converge at 0019 before recovery and release. Run the cheap image qualification early if that uncertainty becomes the release constraint. The register in numeric order is also a valid serial dependency order.

With explicit authorization, 0007 (`src/web`) and 0010 (repository adapter) could progress separately against the frozen snapshot contract. After 0011, GCN and Fink adapters have different source files. Serialize edits to shared schemas, fixtures, application wiring, lockfile, browser harness, register and README. Integrate and rerun boundary tests before advancing dependants.

## Planning check

On 2026-12-18 a local documentation check matched the original README SHA-256, resolved relative links and headings, parsed the JSON examples and confirmed one ready task, an acyclic register and seven detailed tickets. Haversine controls gave 2.6824006″ and 3.4630497″. The supplied JD values round to the selected seconds under the UTC assumption. On local Node, ordinary numeric decoding collapsed the two ID1 tokens to one number. The product test must catch that failure through the URL boundary.

A desk walkthrough started 0001 with one normalized position and no optical seed. A delayed v1 could add history without displacing v2. The real 46458 texts match, so the changed-position control uses separate synthetic data. A failed image left the measurement and source usable. Rewinding from 23:10 to 07:59 required resetting search, scale, selection and pending reads as well as removing the optical point. Independent review found no critical or high issues. Its four medium and two low findings clarified repeat searches, independent named requests, incomplete replies, the import-to-browser path, time evidence and task order. These are design checks. No application or user study has run.

Removed three early costs from the delivery path to A. Streaming adds little before reliable version capture, a survey background requires image registration before it helps and model extraction needs a measured deterministic baseline. Remaining uncertainties are documented historical availability, per-exposure image verification and reuse rights. The earlier case archive was absent. Its original trigger logic could not be inspected. [A1](acceptance.md#case-a) tests the independent path directly.
