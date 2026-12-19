# ISSUE-0001 · Implementation plan

The approved issue and architecture define the scope. Units run in order. Each unit is independently reviewed and committed before the next. The register is the status authority. No implementation or acceptance is implied by this plan.

## Preconditions and gates

HEAD `d0476a0` tracks only README. The existing TypeScript application, tests, package files and documentation are unversioned work outside this issue. They are the observed baseline, not this issue's changes. Before any unit commit, establish an authorized, reviewable versioned baseline containing the prerequisites. Do not stage or adopt unrelated work as an issue change. If other uncommitted files remain, run required gates on HEAD plus this unit's own files in an isolated worktree as required by AGENTS.md. No versioned ignored worktree directory is currently available. Resolve that prerequisite under the applicable instructions or report the blocker. Do not bypass gates or remove other work.

There are no `.github/workflows`. The project gate is `npm run check` after the setup in unit 1, plus the issue's four acceptance commands. Acceptance requires Node 26 LTS, installed locked dependencies and a successful `npm ci`. The current `check` has narrower paths than `docs/acceptance.md:9–11` and lacks the probe script. Unit 1 fixes the check scope. Unit 5 adds the probe script with its entry point. Preserve existing browser tooling. The required dot-wide check must honor stable ignores, including review logs and generated files, and must not reformat the baseline README. Vitest excludes Playwright specs. Do not silently drop existing suites or tools.

Run `npm ci` as dependency setup. It changes installed dependencies and is not a check-only gate. For each unit run its targeted tests, then the fast gates below before securing the unchanged state for an independent cold review. Apply Prettier only to the listed existing formatable files owned by that unit. Use the actual subset present:

```powershell
npx prettier --write <unit-owned-formatable-paths>
npx eslint . --max-warnings 0
npx tsc --noEmit
```

Replace the placeholder with explicit paths from the unit. ESLint and TypeScript check the whole project. Do not mask failures caused by other drafts. Report them and use the isolated gate procedure when required. After review, resolve findings under the review and correction rules in the instructions. Repeat affected targeted tests and fast gates after relevant corrections. Run `npm run check` once in check mode on the final state before each unit commit. Reuse valid evidence on the same relevant state. A check that changes files is red. Record commands, revision or diff, results, counts, failures and limits. Follow the isolated gate and drift rules. Critical units use the designated critical author and reviewer. Run the four acceptance commands together only on the final issue state.

## 1. Toolchain and command contract

**Purpose.** Make the prescribed offline commands discoverable and check all owned files using the existing locked setup.

**Paths.** Change `package.json` and `.prettierignore`. Change `eslint.config.js` if its current ignores do not support the dot-wide command. Change `vitest.config.ts` if Playwright specs are discovered by Vitest. Change `package-lock.json` only if dependency metadata changes. Do not alter browser behavior. Stop and report if another path proves necessary.

**Anchors.** `package.json:9` scripts, `docs/acceptance.md:5` commands, `docs/architecture.md:19` toolchain. Inspect existing configuration and lock before editing.

**Behavior.** Make `check` execute `prettier --check .`, `eslint . --max-warnings 0`, `tsc --noEmit`, and offline `npm test` in order. Configure stable ignores for generated files, local data, gate logs and README. Cover the new fixture and preserve existing source and tests. Retain the strict ESM toolchain and compatible locked dependencies.

**Targeted check.** `npm test -- tests/core`. Record any baseline failure separately. The complete check runs after review as specified above.

**Review focus.** Script scope, ignore coverage, lock consistency, test discovery and unchanged existing tooling. Apply the common fast gates and complete gate before commit.

## 2. Shared lossless decoding [K]

**Purpose.** Preserve data integrity at the common JSON boundary and retain demo ID behavior.

**Paths.** Change `src/adapters/files.ts`, `tests/core/adapter.test.ts`. Add `src/adapters/json.ts` for reusable UTF-8 and duplicate-checked lossless decoding.

**Anchors.** `src/adapters/files.ts:18` `readData`, `src/adapters/demo.ts:127` `loadDemo` and its calls at `:130` and `:132`, `src/adapters/demo.ts:12` ID schema, and `tests/core/adapter.test.ts:86` ID test. The new decoder is planned and has no current caller.

**Behavior.** Extract decoding without changing demo file restrictions, numeric projection or string preservation for `candid` and `circularId`. Reject duplicate members even if equal, malformed JSON and invalid UTF-8. Preserve numeric tokens for the future probe. Test distinct large IDs at the observable demo boundary and duplicate and decode failures. Critical because a shared decoder can silently corrupt identifiers or input data.

**Targeted check.** `npm test -- tests/core/adapter.test.ts`.

**Review focus.** Duplicate keys, escaped strings, arrays, lossless number handling, demo callers and unchanged ID semantics. Apply common gates.

## 3. Geometry controls [K]

**Purpose.** Correct the exact pole invariant and establish spherical controls for later comparisons.

**Paths.** Change `src/core/angles.ts`, `tests/core/geometry.test.ts`, and `tests/core/adapter.test.ts` for snapshot boundary behavior.

**Anchors.** `src/core/angles.ts:6` `separation`, `src/core/snapshot.ts:86` separation caller and `:91` inclusive `inside` result, `src/core/view.ts:1` `Direction`, `tests/core/geometry.test.ts:7` controls.

**Behavior.** Preserve the vector separation and arcsecond output. Make exact poles independent of RA. Extend existing A, B3 and C05 controls and test both poles directly, antipodes, near coincidences, symmetry and range using generated cases. Extend the snapshot test with generated radius boundaries at the existing `inside` result, including exactly at and just outside the radius using full precision. Do not use oracle tolerance as a radius allowance. Record fast-check failing seeds. Establish the observed old same-pole residual and fixed result. Critical because incorrect geometry changes scientific eligibility.

**Targeted check.** `npm test -- tests/core/geometry.test.ts tests/core/adapter.test.ts`.

**Review focus.** Pole and seam behavior, numerical precision, shared snapshot caller, independent expected values and meaningful generated controls. Apply common gates.

## 4. Normalization and decision [K]

**Purpose.** Validate the normalized position losslessly and decide whether it generates a cone.

**Paths.** Add `src/core/position.ts`, `src/adapters/position.ts`, `tests/core/position.test.ts`. Plan exports pure validation and normalization and `decidePosition` in `src/core/position.ts`, and `decodePosition` in `src/adapters/position.ts`. `decodePosition` calls the shared decoder from unit 2 and pure validation and normalization, then returns a validated localization or rejection. Planned `src/app/probe.ts` calls `decodePosition` and, on success, calls `decidePosition` in unit 5.

**Anchors.** `docs/architecture.md:36` Cone and lossless boundary, `docs/event-correlation.md:33` search policy, `docs/acceptance.md:31` A1 input, `docs/issues/ISSUE-0001/architecture.md:5` boundary and `:15` policy. The named symbols and callers are planned.

**Behavior.** Validate envelope and fields before policy. Preserve decimal tokens through exact range and radius eligibility decisions, including conversion from arcminutes. Preserve opaque origin. Accept RA 360 exactly and normalize it to zero. Reject `360.00000000000001`, out-of-range Dec, nonfinite or malformed quantities, unknown units and nonpositive supplied circle radii with field reasons. Support Dec endpoints. Accept exactly 20 arcsec and defer `20.000000000000001` arcsec and 3 arcminutes after conversion to 180 arcsec. Defer unknown radius, frame, shape and nonstationary input with reasons. Invalid input takes precedence over deferral. Emit only the four specified Cone fields for supported inputs. Confidence does not select work. Test validation and normalization separately from the decision, then test their composition with exact and adjacent boundaries, unsupported and invalid combinations, unknown frame and units. Critical because numerical rounding or validation order changes search decisions.

**Targeted check.** `npm test -- tests/core/position.test.ts`.

**Review focus.** Exact decimal comparisons before conversion, finite output, units, validation precedence and no provider syntax or I/O in core. Apply common gates.

## 5. Offline CLI and acceptance [K]

**Purpose.** Exercise the actual file-to-decision path with no network or hidden optical input.

**Paths.** Add `src/app/probe.ts`, `fixtures/a/position.json`, `tests/core/probe.test.ts` and `tests/core/probe-network-guard.cjs`. Change `package.json` to add the tsx probe script. Change `package-lock.json` only if package metadata needs synchronization.

**Anchors.** `docs/acceptance.md:9` commands and `:31` normalized A1, approved architecture's boundary and verification sections. `docs/acceptance.md:56` A6, `docs/issues/ISSUE-0001/architecture.md:7` dependency path and `:35` verification. Planned `src/app/probe.ts` calls `decodePosition` from `src/adapters/position.ts` and calls `decidePosition` from `src/core/position.ts` only after successful validation.

**Behavior.** Read the requested local file through the shared lossless decoder and position adapter. Emit JSON decision and exit 0 for cone or explained deferral. Emit a field reason, no request and nonzero exit for invalid input. Run A1 in a temporary isolated staging directory containing only the required application and core files, runtime dependencies and the A1 position fixture. Do not copy optical data or later reports, including `fixtures/a/evidence/cone.json`. Spawn the real CLI there and assert exit 0 and exactly the four specified Cone fields and values, with no object parameter. Exercise an independent A6 input with changed origin and coordinates through the same CLI, and assert that its output reflects the changed origin and both changed coordinates. Check process exit and output for one representative malformed document, one invalid field and one deferral. Unit 2 and unit 4 own the exhaustive direct cases. Preload `tests/core/probe-network-guard.cjs` in the child process to intercept Node network connection and DNS entry points, record any attempt in a dedicated temporary marker and deny it. Assert that the marker is absent after the child exits, so an attempt caught by application code still fails the test. Exercise the guard with a child that catches a denied connection and verify the marker causes failure. Record the isolation and network-denial mechanism and result. If the isolation or network denial cannot be established, report the missing evidence and do not claim offline acceptance. Critical because the CLI is the external input boundary and controls the actual decision.

**Targeted check.** `npm test -- tests/core/probe.test.ts`, followed by `npm run probe -- fixtures/a/position.json`.

**Review focus.** Actual process exit and output, no network side effects, A1/A6 independence, field errors and lossless boundary. Apply common gates.

## Acceptance and handoff

After the units are complete, run and record `npm ci`, `npm run probe -- fixtures/a/position.json`, `npm test -- tests/core` and `npm run check` on the final relevant state. Record command results, relevant counts, revision or diff, failures and skipped checks in this plan. Verify the controls and offline CLI evidence rather than relying on an author's assertion. Obtain required human acceptance. At implementation start mark ISSUE-0001 IN_PROGRESS in `PROJECT_PLAN.md`. After checks and recorded evidence mark it REVIEW. Only after human acceptance mark it DONE, record results and limits there, update affected contracts where needed and name the next action. Follow the documentation commit gate rules. Do not open or implement a follow-up issue as part of this plan.

## Implementation record

The following entries describe the tested changes on top of each named revision. All commands used the locked Node project. The project gate ran in an isolated worktree. The initial `npm ci` installed 141 packages and warned about the esbuild postinstall approval setting. No approval settings were changed.

### [x] 1. Toolchain and command contract

Base `384579f`. A misformatted A1 file in an isolated copy escaped the old path list and failed `prettier --check .`. Correcting it cleared the check. The first log omitted output and the repeat captured it. `npm test -- tests/core` passed 13 tests. `npx prettier --write package.json`, `npx eslint . --max-warnings 0` and `npx tsc --noEmit` passed. Independent review found no issues. `npm run check` passed with 13 tests. The probe is due in unit 5.

### [x] 2. Shared lossless decoding

Base `41534d4`. The parser collapsed equal duplicate members, and numeric conversion merged adjacent IDs and rounded the over-limit radius to 20. `npm test -- tests/core/adapter.test.ts` passed 10 tests covering the shared decoder and demo caller. Prettier on the three owned TypeScript files, project-wide ESLint and TypeScript checks passed. Independent review found no issues. `npm run check` passed all 18 tests.

### [x] 3. Geometry controls

Base `4852506`. An initial counterexample run reported two unhandled promise errors. After awaiting the generated cases, `npm test -- tests/core/geometry.test.ts tests/core/adapter.test.ts` showed two failures on the old geometry (seeds `1598638882` and `-1111783461`). A shared pole at RA 0° and 135° now yields exactly zero instead of a residual of about 2.33 × 10⁻¹¹ arcsec. The same command passed all 22 tests including generated containment boundaries. Prettier on the three owned files, project-wide ESLint and TypeScript checks passed. Independent review found no issues. `npm run check` passed 22 tests.

### [x] 4. Normalization and decision

Base `f46a9fb`. Converting both `0.33333333333333333` and `0.33333333333333334` arcmin to a binary float first produced 20 arcsec. The new decision qualifies the first and defers the second. `npm test -- tests/core/position.test.ts` passed 35 cases after adding the directory check. The adapter represents an explicitly unknown radius as `null`. A missing field or a radius that cannot be represented as a finite positive number in arcseconds is invalid. The three owned files passed Prettier, project-wide ESLint and TypeScript checks. Independent review found no issues. `npm run check` passed 57 tests.

### [x] 5. Offline CLI and acceptance

Base `b1f422a`. The probe script was initially absent. The first isolated test run counted a local tsx pipe as an external attempt. The guard now denies this pipe separately. Independent review identified U5-01. The existing A1 case now also checks the entire allowed input including the radius. `npm test -- tests/core/probe.test.ts` passed seven cases after the correction. Prettier on the changed test, `npx eslint . --max-warnings 0` and `npx tsc --noEmit` passed.

The isolated test stages the executable TypeScript modules, required packages and A1 fixture outside the checkout. Node file permissions restrict reads. The preloaded guard records connection and DNS attempts before throwing. Both negative controls caught the error and still triggered the marker. These checks cover the instrumented Node APIs. Worker and child process permissions remain enabled for the toolchain. This is not a system-wide network sandbox.

Final checks used Node 26.5.0 and npm 11.17.0 on the versioned project plus the CLI changes, excluding unrelated drafts.

| Command | Result |
| --- | --- |
| `npm ci` | Exit 0, 141 packages installed. The esbuild approval warning remained. |
| `npm run probe -- fixtures/a/position.json` | Exit 0. Only `origin` (GCN/44075/FXT), `raDeg` (149.9287), `decDeg` (0.4177) and `radiusArcsec` (10). |
| `npm test -- tests/core` | All 64 tests in four files passed. |
| `npm run check` | Formatting, lint, type checking and all 64 tests passed. |

No CI workflows were present. Browser, live service and storage checks are outside this issue. Human acceptance of `c5ea619` was recorded on 2026-12-19. See the [summary](summary.md).
