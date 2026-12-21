# ISSUE-0023 verification record

This record describes local evidence. Status is in the [register](../../../PROJECT_PLAN.md#task-register) and [context](kontext.md#stand). It does not claim exhaustive coverage or external acceptance.

## Setup and checks

Windows 11 Pro on an i9-11900KF with 32 GiB RAM used Node 26.15.1, npm 11.21.3 and Rust 1.100.1 MSVC. A separate LF checkout of afbd768 used fresh npm, Cargo and Chromium caches with `npm ci`, `cargo fetch --locked` and `playwright install chromium`. Generated Cargo files initially caused the documented verification failure. The [issue context](kontext.md#unit-1---generated-output) records the correction and hosted result.

A second fresh checkout of c620059 used those caches offline without local packages. `npm ci`, `cargo fetch --locked`, `npm run probe -- fixtures/a/position.json`, `npm run build`, and, from `crates/replay-evidence`, `cargo run --locked --offline --example replay -- 2026-03-22T04:35:00Z` and `cargo run --locked --offline --example case_b` ran. JSON output was identical before and after the ignore correction. A third checkout installed with `npm ci --omit=dev` and two packages produced the same A1 result.

Public `npm run verify` initially timed out after 30 seconds in the 1280 px clock test while the slider was present. The cause remains open. Three targeted repeats with trace and a complete unchanged rerun passed. The repeats were [local checks](kontext.md#local-checks) outside `npm run verify`. The latter reported 188 Cargo tests including doctests, 65 Vitest tests, 30 Playwright tests, 132 TIME1 browser schedules and 13 workspace scenarios. Three private Cargo tests, one image-dependent Playwright test and local preview checks were skipped in the public checkout. The IRSA fallback without images was tested. The separate integrated Unit 1 run on the same sources reported 191 Cargo, 65 Vitest and 31 Playwright tests and displayed all six verified IRSA images at both sizes.

The README default and pilot walkthroughs ran locally outside `npm run verify` on port 4184 because 4183 was occupied, using the Rust `--test-port` option. The 1440 × 900 pilot field screenshot had the same SHA-256 as the README PNG. The pilot was checked at both viewports. No live provider requests were made.

## Requirements and evidence

- **R1** uses the clean probe, replay and browser checks above. A1 emits a cone without an object ID. See the [A1–A6 and UI1 contracts](../../acceptance.md#case-a).
- **R2** uses the offline Case B reconstruction and the [B and C controls](../../acceptance.md#case-b). The B1 control includes version 1 and the B3 separation was 3.4630497 arcsec. ID1 checks exact detection identifiers across the documented boundaries. The bounded grammar can leave claims unresolved.
- **R3** uses TIME1 browser schedules and permutation checks. Additional [local checks](kontext.md#local-checks) outside `npm run verify` passed 720 permutations at four cutoffs with and without duplicates. Clock coverage starts at 1972-01-01 UTC and excludes 2027-06-28 UTC, as recorded in [ISSUE-0019](../ISSUE-0019/kontext.md#unit-1). Historical availability limits remain in [TIME1](../../acceptance.md#integrity-and-operations).
- **R4** uses the desktop and phone browser runs, walkthroughs and [UI and map contracts](../../acceptance.md#browser-and-map).
- **R5** uses the image fallback and the separate private image run above, alongside [A3–A5](../../acceptance.md#case-a). The local IRSA run binds verified trios to exactly two detections. Private IRSA images are unavailable in the public checkout.
- **R6** uses the workspace scenarios and recovery tests against SQLite. Scripted GCN and Fink workspace scenarios include partial progress and resumption. After the public suite, an existing recovery test was extended to check manifest software identity directly against the build ID. All three recovery tests passed with that change in the separate second checkout. Recovery boundaries remain as documented in the [drill](../../recovery.md).
- **R7** uses the clean setup, examples and public verification above, with the private and timeout limitations recorded here.

Synthetic delivery schedules do not establish historical priority. No live Fink behavior or historical availability is established.

## Local performance profile

These [local measurements](kontext.md#local-checks) ran outside `npm run verify`. The synthetic dataset followed the scale in the [recovery drill](../../recovery.md). It contained the bound EP260321a case, 1,000 reports and 10,000 saved lookup rows on disk. No lookup was selected and no images were present. Each run used a fresh Chromium context at 1280 × 800 with the server ready. File caches were not cleared. Navigation ended when the heading and cutoff appeared plus two frames. Then 50 View reports confirmations used cutoffs from 04:35:01 through 04:35:50 UTC, including local HTTP and no external traffic. The same 1,000 reports remained in the revision and the case and time were checked.

The debug build, as used by `npm start`, ran on a copy of the original dataset. First view took 937 ms and p95 cutoff change took 1032 ms. Local API p95 was 993 ms, including 990 ms p95 until first response data. The release build used `cargo build --release --locked --offline --example workspace --bin recovery` on a fresh CLI-restored copy. First view took 334 ms, cutoff p95 298 ms and API p95 259 ms. Both used the synthetic `--test-gcn` profile. The debug cutoff result misses the 500 ms engineering goal. These measurements do not generalize to real datasets or human reading time.

Preparation first failed with `EEXIST` on an existing fresh temporary destination. Entries were then copied individually. An initial smoke check reported `wrong view` while checking the old input filled by the test. After replacing that element, a fresh API request and case and time checks, the smoke check and both runs passed. No application change was made.
