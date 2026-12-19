# ISSUE-0004 · Browser connection

## Anchors

- docs/issues/ISSUE-0004.md:11–31 and docs/sky-map-and-replay.md, Guided replay · initial 04:34 UTC, step to 04:35, 08:00 and 23:10, rewind. Reports and evidence accessible.
- docs/acceptance.md:44–56,109–116 · A2, UI1 and TIME1 within the browser slice. Only serve the eligible prefix.
- docs/architecture.md, ADR-003 and ADR-006 · host validation, loopback only, same origin and inert source text.
- src/core/view.ts and crates/replay-evidence/examples/browser.rs · shared TypeScript view and Rust transport interface. src/web/details.ts and src/web/main.ts render and update the case. Shared UI work integrated. Preserve the 08:01 preview alongside the 04:34 pilot.
- crates/replay-evidence/src/core/correlation.rs, src/core/angles.rs and docs/issues/ISSUE-0003/kontext.md · shared Rust evaluator and point-1 decision.

## Checks

From crates/replay-evidence use cargo fmt, cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and targeted cargo tests. At the repository root build the existing UI and exercise Chromium against the Rust example on a separate port, with external requests denied. Use 1280 × 800 and 390 × 844. Keep logs under the local ISSUE-0004 gate directory.

## Out of scope

No modifications to the concurrent web application, project plan, npm tooling or ISSUE-0001. No new map, persistence, real cutouts or live requests. Browser checks of the prototype alone cannot establish acceptance of the Rust integration.

## Deferred

None. M3–M5 from preparation were corrected in the shared UI. The browser test measures 44 × 44 px controls on mobile, checks focus after closing the dialog and checks later-edits warnings beside the sources.

## Stand

Technical acceptance. Round 1 closed with no blockers. Manifest matched integration-r1/. All findings resolved in integration-fixes.md. Early input initially displaced 04:34 to 08:00. Corrected initialization and an interim ARIA mismatch. The pilot now retains its visible simulation label, supports 44 px controls and clears stale dialog state on rewind. No open findings. ISSUE-0005 can proceed.

Isolated on ea6debf with the completed parity changes, accepted Rust evaluator and private local package. npm ci --offline --no-audit --no-fund used the locked dependencies and the provisioned Playwright Chromium. Reproduced Windows bind error 10048 while the existing demo used port 4183. npm run verify passed formatting, lint, types, 64 Vitest tests, build and 11 Playwright tests. npm run verify:rust passed formatting, Clippy, 22 regular tests, a compile-fail example, two private ZTF checks and browser journeys on 1280 × 800 and 390 × 844. Includes 132 cold TIME1 views and A6 on both layouts. See final-verify.log and final-rust.log. No provider traffic or claim of historical availability. The guided pilot starts at 04:34. The separate comparison demo retains 08:01.

## Earlier preparation

Independent preparation for the first browser slice. The prototype then started at 08:01 UTC and computed its own view with different synthetic deliveries. It could not demonstrate the required initial 04:34 prefix over Rust evidence. Shared prerequisites and register acceptance remain pending.

Round 2 closed with no blockers. The browser-r2 manifest matched before N1 correction. See findings-r2.md and fixes-r2.md in the ISSUE-0004 gate directory. H1, M1, M2 and N1 resolved. M3–M5 reported for the concurrent UI. The test-only browser_controls example feeds Playwright cold responses. The expanded Rust and Chromium checks passed including 48 TIME1 and 12 A6 cold views. Both viewports also matched cold marker, timeline and detail states at exactly 07:59:00 after rewind. No external traffic or public test endpoint.

d0476a0 plus the Rust crate, A fixtures and prototype UI. Initial Rust test failed on missing view. The Windows oversized header test saw a TCP reset with surplus bytes, then passed with the exact incomplete 8192-byte header, returning 431. cargo test --locked --offline --test browser passed 4 tests, fmt and Clippy passed. npm ci --offline --no-audit --no-fund in an isolated source copy succeeded. npm run verify passed checks (13 tests) and build but the then-configured test port was in use. npm run e2e after release passed 10 tests, one optional image test skipped. cargo build --locked --offline --example browser and node tests/browser.mjs passed HTTP and both Chromium sizes with the fresh build after synchronizing modal close. Byte-level prefix replacement and removal are exercised at the JSON boundary. Initial Chromium run exercised the pilot including DOM rewind and reload.

Final checks on 2026-12-19 · cargo test --locked --offline passed 14 integration tests and one compile-fail example. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and the browser runner's Prettier check passed. Compared UI source and bundle hashes with the isolated build. No CI workflows or versioned gitignore on this HEAD. No commit, release or register change. Next integrate the shared Rust geometry after 0001, resolve the three shared UI items, and verify before formal acceptance. ISSUE-0005 needs observation-specific image handling and separate acceptance.
