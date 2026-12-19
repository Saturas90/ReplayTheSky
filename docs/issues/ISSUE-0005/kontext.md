# ISSUE-0005 · Observation-specific media

## Anchors

- docs/issues/ISSUE-0005.md:11–31 and docs/acceptance.md:44–56,99–105,116 · A3–A5, raw ID1, TIME1. Keep the unverified pilot, synthetic success controls and two epochs separate.
- docs/data-sources.md:65–72 · cutout identity, reference and image binding. No request for the latest image. No external requests or unverified pixels.
- docs/sky-map-and-replay.md:16–28 · together at one cutoff, accessible choices, unknown subtraction sign, evidence and links.
- crates/replay-evidence/examples/browser.rs, examples/browser/view.rs, tests/browser.mjs and src/web/details.ts · existing browser API and UI. The UI renders sourceUrl, labels and image states. The Rust side owns eligibility, mapping and explanation. Retain the existing default behavior and allowlist. Keep the separate image-control dataset explicitly labelled.
- docs/issues/ISSUE-0004/kontext.md · accepted Rust integration. Keep the synthetic controls separate from the optional private ZTF package.

## Checks

From crates/replay-evidence use cargo fmt, cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and targeted cargo tests. Exercise the Rust example and Playwright runner at both supported viewports, then project verification. Logs in the ISSUE-0005 gate directory.

## Out of scope

No live fetch, real image qualification, storage, change to the shared prototype sources, original plan or ISSUE-0001. No claim that a simulated receipt or labelled control is historical data.

## Deferred

None. The shared UI now shows the measurement and per-image receipt or reason, separate band symbols, and full IDs for otherwise identical choices. Browser controls cover the three earlier findings M2–M4.

## Stand

Technical acceptance. Round 1 closed with no blockers. Manifest matched integration-r1/. M1 and M2 resolved with tests in integration-fixes.md. Changing a measurement and pressing Escape returns focus to Evidence. The light curve has 44 px hit areas on both layouts. The integrated Rust checks used the dedicated test port 4184. See the issue gate logs. No open findings. The next priority is ISSUE-0007.

Isolated on ea6debf with the completed integration. A changed RA that rounded to 149.9287041 initially exposed all three private images. The raw-coordinate test now rejects that response and accepts equivalent decimals. cargo fmt --check and cargo clippy --locked --offline --all-targets -- -D warnings passed. The historical Rust and since-removed TypeScript service verification runs each passed 64 Vitest and 11 Playwright tests. The default Rust route additionally passed with 22 regular tests, a compile-fail example, two private ZTF checks, A3–A6, ID1 through the link, and 132 cold TIME1 views across 1280 × 800 and 390 × 844. See also angle-binding-*.log for the original failure and the fix. The two-epoch control releases labelled synthetic images at 08:05. Separate local ZTF previews are checked against the pinned package only. No independent FITS or WCS verification, live service, publication or rights determination.

## Earlier preparation

Independent preparation for the final part of the offline demonstration. Prerequisite acceptance remains pending. Round 1 closed with no blockers. Snapshot media-r1 matched before correction. See findings-r1.md for M1, repeated deliveries, and the shared UI follow-ups. The first failing test showed an empty link instead of the scoped cutout URL. The new tests also cover swapped bytes and two adjacent raw ID1 integers through selection and links.

On d0476a0 plus the in-progress prototype and Rust crate, cargo test --locked --offline --test browser passed five tests after correcting an interim lifetime error. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, Prettier on the browser runner and cargo build --locked --offline --example browser passed. node tests/browser.mjs exercised both viewports, HTTP, A3–A6, ID1 and 132 TIME1 cold views. npm run verify passed in the isolated copy with 13 unit and 10 browser tests, one optional prototype image case skipped. No real cutouts or SQLite. Known shared UI issues remain in the ISSUE-0004 context.

2026-12-19 · M1 resolved in src/core/media.rs and examples/browser/view.rs. Identical bytes no longer invalidate an image or add replay steps. Changed bytes remain a conflict once eligible. The regression failed before correction and passed afterwards. See fixes-r1.md and the m1 logs. All 15 Rust integration tests and one compile-fail example passed with cargo test --locked --offline. The two-epoch server was verified on both viewports. No register edits, commits or publication. Next integrate the shared geometry after 0001 and resolve the shared UI issues from 0004 and 0005 before accepting A or starting dependent B work.
