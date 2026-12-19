# Context · ISSUE-0001

## Anchors and norms

- `PROJECT_PLAN.md:56`: ISSUE-0001 has no prerequisites. The register owns its current status. `PROJECT_PLAN.md:56`–`58` and `PROJECT_PLAN.md:84`: the offline query precedes timed delivery and attachment. `PROJECT_PLAN.md:80`: status transitions.
- `docs/architecture.md:19`: use strict TypeScript ESM and locked npm tools. `docs/architecture.md:25`: the core excludes I/O and provider syntax.
- `docs/acceptance.md:5`: clean setup and probe, test and check commands. `docs/acceptance.md:31`: A1 normalized input. `docs/acceptance.md:51`: A1 search outcome.
- `docs/event-correlation.md:33`: stationary J2000 circles with `0 < r <= 20″` generate work. Unsupported cases have reasons. `docs/event-correlation.md:36`: vector separation, coordinate validation and inclusive full-precision comparison.
- `docs/acceptance.md:72`: B3 is 3.4630″ ± 0.01″. `docs/acceptance.md:84`: C05 seam is 7.2″ and C06 converts 3′ to 180″. `docs/acceptance.md:124`: PROP1 generates geometric controls and records failing seeds.
- `docs/architecture.md:36`–`58`: Cone fields and field-level rejection. Decode lossless JSON before Zod and reject duplicate members.
- `src/adapters/demo.ts:23`: the J2000 literal rejects an unknown frame, which the probe must defer. `src/adapters/files.ts:18`–`32`: reuse lossless decoding and duplicate checks while keeping the demo filename and numeric projection rules with their caller.
- `src/core/view.ts:1`, `src/core/angles.ts:6` and `src/core/snapshot.ts:86`: shared direction, spherical separation and its existing snapshot caller. `tests/core/geometry.test.ts:7`: deterministic controls already cover A, B3, C05, a pole and an antipode.
- `src/adapters/demo.ts:127`–`132` and `tests/core/adapter.test.ts:86` cover the demo decoder's callers and ID regression test. The snapshot reports containment at `src/core/snapshot.ts:91`. See `tests/core/adapter.test.ts:43` for the existing assertion.
- `docs/acceptance.md:56` covers the A6 variation. `docs/issues/ISSUE-0001/architecture.md:7` and `docs/issues/ISSUE-0001/architecture.md:17` govern the application boundary and the decimal limits.

## Tests and existing work

The existing geometry suite passed in isolation. During the architecture check, the demo accepted the original fixture and rejected the same 44075 position with `frame` set to `"unknown"`. The A, B3 and C05 separations met the tolerance. The same north pole at RA 0° and 135° gave a residual of about 2.33 × 10⁻¹¹ arcsec. See `architecture-probe-r1.log` in the issue gate logs. These observations cover the existing demo and geometry only.

Run the four commands listed in the issue. Check A at 2.6824″, B3 and C05 against independent expectations. Exercise invalid values, deferrals, radius boundaries and generated geometry. Existing `package.json` and `src/core/angles.ts` are unaccepted setup. At baseline, `package.json:9`–`16` lacked `probe`. The original `check` used `prettier --check` and covered only `fixtures/ui` among fixtures, leaving the planned `fixtures/a/position.json` outside its scope. See `docs/acceptance.md:9`–`11` for the expected commands.

## Deliberately irrelevant

Live provider access, later report extraction, browser, persistence and physical association belong to later work.

## Deferred

None identified in this draft.

## Stand

The ISSUE-0001 specification was approved at Git blob `910c38e93224e499d579efb772c38280803c434d`. Round 1 closed with all four findings addressed. See `issue-r1/`, `findings-r1.md` and `corrections-r1.md` in the issue gate logs.

The [ISSUE-0001 architecture](architecture.md) was approved at Git blob `55d55a0761d35a74569ff1b4078a3c814f497a93`. Round 1 closed with A1 and A2 addressed. See `architecture-r1/`, `architecture-findings-r1.md` and `architecture-corrections-r1.md` in the issue gate logs.

ISSUE-0001 [implementation plan](implementation-plan.md), round 2. Independent review closed with P1–P4 resolved and no critical or high findings. P5 was applied. No findings remain open. See `plan-r2/`, `plan-findings-r2.md` and `plan-corrections-r2.md` in the issue gate logs.

The implementation plan was approved at Git blob `8b06385be93718237bf34ef77f52501b6f536d55`. The prerequisite baseline captures the existing TypeScript application, its toolchain and tests, image-free demo fixtures and project specifications before any unit changes. The existing ignore rules exclude local worktrees. Separate Rust work, other issue notes, raw evidence and media stay outside this change.

## Implementation status

Unit 4 complete. Round 1 closed with no findings, snapshot `u4-r1/`. `npm run check` passed 57 tests. Next is unit 5. The CLI calls `decodePosition(path)` in `src/adapters/position.ts` and passes a successful result’s value to `decidePosition` in `src/core/position.ts`. The register is IN_PROGRESS.
