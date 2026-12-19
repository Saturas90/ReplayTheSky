# ISSUE-0001 · Closure summary

The [offline position query](../ISSUE-0001.md) was accepted on 2026-12-19 at `c5ea619`. The implementation follows the [approved architecture](architecture.md). A1 produces a cone for GCN/44075/FXT at RA 149.9287°, Dec 0.4177° and radius 10 arcseconds. The probe decides from the validated localization whether it is a stationary J2000 circle with a radius up to and including 20 arcseconds. A 3 arcminute radius converts to 180 arcseconds and is deferred with a reason. Spherical geometry was checked separately for shared distance calculations.

All 58 versioned files at acceptance matched the Unit 5 manifest. All five units passed independent review and project gates. Unit 5 finding U5-01 was corrected and no findings remain open. The [implementation record](implementation-plan.md#implementation-record) records the checks, failures and corrections. Its final evidence was reused for closure without rerunning the suite.

- `npm ci` succeeded with 141 packages installed and an esbuild approval warning.
- `npm run probe -- fixtures/a/position.json` exited 0 with the four expected A1 fields.
- `npm test -- tests/core` passed 64 tests in four files.
- `npm run check` passed formatting, lint, type checking and all 64 tests.

The isolated CLI test covers instrumented Node connection and DNS APIs. At acceptance, worker and child process permissions remained enabled. The current isolated test requires neither permission. It does not establish system-wide network isolation. Browser, live service and storage checks are outside this issue. No work is deferred.

ISSUE-0002 has its prerequisite and frozen inputs available. Its next step is the issue phase.
