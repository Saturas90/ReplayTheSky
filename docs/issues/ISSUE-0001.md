# ISSUE-0001 · Offline position query

## Goal and user value

A reported sky position should produce a reproducible offline search decision before an optical counterpart is named. This is the first step towards a source-backed replay. It does not establish a physical association.

## Prerequisites and context

None. This is the first READY issue in the [register](../../PROJECT_PLAN.md#task-register). ISSUE-0002 follows it. Follow [ADR-002 and ADR-003](../architecture.md), [A1](../acceptance.md#case-a), [B3](../acceptance.md#case-b) and [C05–C06](../acceptance.md#case-c).

A position search can begin from the reported localization alone. A later named search depends on an optical name and is a separate origin. The plan selects the independent position search first. Spherical geometry handles the RA seam and high declination where a planar approximation can fail. The project selects the vector method in [search and attachment](../event-correlation.md#search-and-attachment).

There are no open questions identified for this issue.

## Scope

Provide a private ESM npm setup and normalized offline position query. Ingestion and timed evidence belong to ISSUE-0002. Candidate evaluation belongs to ISSUE-0003, browser interaction to ISSUE-0004 and storage to ISSUE-0010. This issue does not perform an optical lookup or establish a physical association.

## Expected changes

Provide `src/core` for pure geometry and decisions, `src/app/probe.ts` for JSON input and output, `fixtures/a/position.json` and focused `tests/core`. The adapter reads the fixture and validates input before supplying core values. Use the `Cone` fields in ADR-003. Inspect existing setup and geometry and supplement them as needed. Their presence is not acceptance evidence.

Install and lock compatible TypeScript, Node types, tsx, Vitest, fast-check, ESLint with TypeScript support, Prettier, lossless-json and Zod. Configure strict type checking and the [initial scripts](../acceptance.md#commands). The probe runs offline and sends no external request. Core geometry is independent of files and network access.

## Automated acceptance

| Input or check | Expected result |
| --- | --- |
| A1 normalized position, with no optical ID or later report | JSON cone contains `origin: "GCN/44075/FXT"`, `raDeg: 149.9287`, `decDeg: 0.4177` and `radiusArcsec: 10`, without an object parameter. Exit 0. |
| Stationary J2000 circle with finite `0 < r <= 20` arcsec | Query at its own centre. A radius of 20 arcsec is accepted. |
| An otherwise valid J2000 circle of 10 arcsec with `stationary: false` | Explained deferral, no search request, exit 0. |
| Unknown frame, unsupported region or radius 3 arcmin | Explained deferral, exit 0. Normalize 3 arcmin to 180 arcsec, not 3 arcsec. |
| Invalid unit, declination or nonfinite value | Nonzero exit with a field reason. |
| Coordinates | Validate RA in [0°, 360°), normalize the documented 360° endpoint to 0°, and allow Dec in [−90°, 90°]. At a pole RA does not affect distance. |
| A, B3 and C05 direction controls | Separations are 2.6824, 3.4630 and 7.2 arcsec respectively, each within 0.01 arcsec. Use full precision for the inclusive radius test. Oracle tolerance does not extend the radius. |
| A6 probe variation | Change the origin and coordinates while retaining a valid input. The CLI output reflects the changed origin and coordinates. |
| PROP1 geometry | Generate coordinate pairs, poles, antipodes, near coincidences and radius boundaries. Check symmetry and the 0–180° range. Record failing seeds. |

Run `npm ci`, `npm run probe -- fixtures/a/position.json`, `npm test -- tests/core` and `npm run check`. Record actual commands, results and limits.

## Critical review

A planar distance can pass a central example and fail at the seam or high declination. Treating arcminutes as arcseconds can turn a deferred region into a query. Exercise these counterexamples and the distinction between invalid input and a valid unsupported search.

## Completion and handoff

Record commands and results in the plan. Update the register after acceptance. ISSUE-0002 becomes actionable only after acceptance is evidenced and its prerequisites are satisfied. If rollback is needed, check later dependencies and revert only this issue’s changes.

