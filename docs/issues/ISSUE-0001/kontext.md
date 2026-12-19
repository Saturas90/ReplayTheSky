# Context · ISSUE-0001

## Anchors and norms

- `PROJECT_PLAN.md:56`: ISSUE-0001 has no prerequisites. The register owns its current status. `PROJECT_PLAN.md:56`–`58` and `PROJECT_PLAN.md:84`: the offline query precedes timed delivery and attachment. `PROJECT_PLAN.md:80`: status transitions.
- `docs/architecture.md:19`: use strict TypeScript ESM and locked npm tools. `docs/architecture.md:25`: the core excludes I/O and provider syntax.
- `docs/acceptance.md:5`: clean setup and probe, test and check commands. `docs/acceptance.md:31`: A1 normalized input. `docs/acceptance.md:51`: A1 search outcome.
- `docs/event-correlation.md:33`: stationary J2000 circles with `0 < r <= 20″` generate work. Unsupported cases have reasons. `docs/event-correlation.md:36`: vector separation, coordinate validation and inclusive full-precision comparison.
- `docs/acceptance.md:72`: B3 is 3.4630″ ± 0.01″. `docs/acceptance.md:84`: C05 seam is 7.2″ and C06 converts 3′ to 180″. `docs/acceptance.md:124`: PROP1 generates geometric controls and records failing seeds.
- `docs/architecture.md:36`–`58`: Cone fields and field-level rejection. Decode lossless JSON before Zod and reject duplicate members.
- `src/adapters/demo.ts:23` restricts the demo to J2000. The probe defers an unknown frame. `src/adapters/files.ts:18` retains demo file and numeric projection rules. `src/adapters/json.ts:3` provides the shared UTF-8 and duplicate-checked decoder.
- `src/core/view.ts:1`, `src/core/angles.ts:6` and `src/core/snapshot.ts:86`: shared direction, spherical separation and its existing snapshot caller. `tests/core/geometry.test.ts:7`: deterministic controls already cover A, B3, C05, a pole and an antipode.
- `src/adapters/demo.ts:127`–`132` and `tests/core/adapter.test.ts:104` cover the demo decoder's callers and ID regression test. The snapshot reports containment at `src/core/snapshot.ts:91`. See `tests/core/adapter.test.ts:47` for the existing assertion.
- `src/app/probe.ts:4` calls `src/adapters/position.ts:21` for decoding and `src/core/position.ts:75` for the decision after validation at `src/core/position.ts:34`. The real CLI cases are at `tests/core/probe.test.ts:73` (A1) and `tests/core/probe.test.ts:102` (A6).
- `docs/acceptance.md:56` covers the A6 variation. `docs/issues/ISSUE-0001/architecture.md:7` and `docs/issues/ISSUE-0001/architecture.md:17` govern the application boundary and the decimal limits.

## Tests and existing work

The existing geometry suite passed in isolation. During the architecture check, the demo accepted the original fixture and rejected the same 44075 position with `frame` set to `"unknown"`. The A, B3 and C05 separations met the tolerance. The same north pole at RA 0° and 135° gave a residual of about 2.33 × 10⁻¹¹ arcsec. See `architecture-probe-r1.log` in the issue gate logs. These observations cover the existing demo and geometry only.

The [implementation record](implementation-plan.md#implementation-record) covers all four commands in `docs/acceptance.md:9`–`11`, the independent controls, both pole regressions, radius boundaries and CLI isolation. The baseline lacked the probe script and omitted the A1 fixture from the formatting check. Units 1 and 5 addressed those gaps.

## Deliberately irrelevant

Live provider access, later report extraction, browser, persistence and physical association belong to later work.

## Deferred

None.

## Stand

The ISSUE-0001 specification was approved at Git blob `910c38e93224e499d579efb772c38280803c434d`. Round 1 closed with all four findings addressed. See `issue-r1/`, `findings-r1.md` and `corrections-r1.md` in the issue gate logs.

The [ISSUE-0001 architecture](architecture.md) was approved at Git blob `55d55a0761d35a74569ff1b4078a3c814f497a93`. Round 1 closed with A1 and A2 addressed. See `architecture-r1/`, `architecture-findings-r1.md` and `architecture-corrections-r1.md` in the issue gate logs.

ISSUE-0001 [implementation plan](implementation-plan.md), round 2. Independent review closed with P1–P4 resolved and no critical or high findings. P5 was applied. No findings remain open. See `plan-r2/`, `plan-findings-r2.md` and `plan-corrections-r2.md` in the issue gate logs.

The implementation plan was approved at Git blob `8b06385be93718237bf34ef77f52501b6f536d55`. The prerequisite baseline captures the existing TypeScript application, its toolchain and tests, image-free demo fixtures and project specifications before any unit changes. The existing ignore rules exclude local worktrees. Separate Rust work, other issue notes, raw evidence and media stay outside this change.

### Completion

ISSUE-0001 was accepted on 2026-12-19 at `c5ea619` and is DONE. All five units passed independent review and the project gate. Unit 5, round 1, closed with U5-01 addressed. Snapshot `u5-r1/` and `u5-r1-corrections.md` are in the issue gate logs. The [closure summary](summary.md) records the verified 64-test result and its limits. No findings remain open or deferred.

ISSUE-0002 is READY. Its only prerequisite is complete. The [frozen inputs and synthetic delivery schedule](../../acceptance.md#case-a) and [ID1 tokens](../../acceptance.md#case-c) are available for the issue phase.
