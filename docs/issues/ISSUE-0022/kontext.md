# ISSUE-0022 - From the map to a source

## Anchors

- [Register](../../../PROJECT_PLAN.md#task-register), [quick start](../../../README.md#quick-start), [guided replay](../../sky-map-and-replay.md#guided-replay) and [UI1](../../acceptance.md#browser-and-map). [0006](../ISSUE-0006/kontext.md#stand) and [0019](../ISSUE-0019/kontext.md#stand) accepted. [0020](../ISSUE-0020/kontext.md#stand) passed [Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50790270940) on 6a79bf4.
- README.md covers the original demo. Check controls against src/web, scripts/rust-ui.mjs:65 and crates/replay-evidence/tests/browser/field.mjs:65. A walkthrough that starts at 04:34 in the default demo or requires an external source page to work offline cannot be reproduced. A screenshot from the default demo on a machine with local data could include private pixels.

## Scope and checks

Exercise the actual Rust UI on desktop and a touch viewport, follow a map selection to its source, check time, identity, reason and rewind. Capture an unedited, attributed browser view without private packages or external requests. Keep demo modes distinct and check linked setup instructions. Documentation and screenshot only. Optional recording omitted.

## Walkthrough evidence

On 6a79bf4 the Rust browser example with --test-port and no package flags used the same pilot schedule on isolated port 4184. Chromium blocked off-origin requests and WebSockets. The local Playwright walkthrough passed at 1440 x 900 and 1280 x 800 with mouse input, and 390 x 844 with touch. Six clicks or ten taps reached Evidence from a fresh page. The measured automated intervals of 1.18 to 1.43 seconds include screen captures and exclude reading and scrolling. They do not measure human usability.

The field showed the optical point only after stepping from 04:35 to 08:00. Evidence showed 2.6824 arcsec, detection 3367316265315015017 and the GCN 44075 position. Scrolling brought the source link into view. Its address matched the intended Circular without requesting it. Previous change and a reload removed the optical data. See the [walkthrough](../../../README.md#guided-pilot).

The 1440 x 900 field capture was visually inspected and copied unchanged. Its SHA-256 is 2a13e48963a7714a3e39231fb9ee2c449b6375911fa82f82cd28f1049b4c2f34. Only project UI, local geometry, attributed facts and Inter appear. The pilot has no image package. Attribution follows [0006](../ISSUE-0006/kontext.md#checks). Locally, node pilot.mjs in the gate directory ran the browser checks. From the project root, python with the local docs.py path checked relative links and anchors in seven documents, 13 named npm scripts against package.json, the mention of npm test in the README and the screenshot hash and dimensions. This documentation check did not run npm test.

## Vertagt

None.

## Stand

ISSUE-0022 accepted on 6a79bf4 plus guide-commit/. Round 1 on guide-r1/ closed without blockers. R1-01 to R1-03 resolved in guide-r1/findings.md and fix.diff. The documentation checks passed, including 138 relative links and anchors. Offline npm run verify passed on unchanged guide-input/ with 191 Cargo tests, 65 Vitest tests, 31 Playwright tests and the replay and workspace suites. No required check was skipped. Check hosted Verify, then proceed to ISSUE-0023.
