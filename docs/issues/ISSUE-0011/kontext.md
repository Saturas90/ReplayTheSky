# ISSUE-0011 · Import a local Circular and open its revision

## Anchors

- PROJECT_PLAN.md:65–71,84. [Storage acceptance](../ISSUE-0010/kontext.md#stand) and DB1 results. Use the existing Rust store with a separate local profile. Keep the synthetic schedule and local received-time evidence isolated.
- docs/data-sources.md:5–33,41–43, docs/event-correlation.md:5–16,20–29 and docs/acceptance.md:18,85–88,124–126. Bounded grammar for Circular JSON, scoped exact names, multiple citations, subject-specific polarity, explicit gaps, byte anchors in the exact decoded field. No inference of physical identity.
- docs/architecture.md:27–38,62–70,89–110,118. Strict input handling, local POST only with session token, bounded plain-text rendering, no paths from uploads, no state changes on reads.
- crates/replay-evidence/src/app/mod.rs:49–190, src/adapters/sqlite/mod.rs:167–235,297–482. The Repository pins membership. Re-evaluate the eligible inputs for a cutoff. The demo server is in examples/browser.rs. Browser interaction stays in src/web.

## Units

1. Rust Circular decoder and extractor, persistent import service, received-time eligible case data and source slices. Target real temporary database tests for C01–C04, DATA1, restart and revision isolation.
2. Rust local server and browser integration via npm run start on 127.0.0.1:4173. Test real import from an empty temporary store, display, source passage and pinned link after restart at both sizes. Keep npm run demo independent.

## Verification

Run the relevant Cargo tests with --locked --offline, cargo fmt --check and cargo clippy --locked --offline --all-targets -- -D warnings, npm run lint, then npm run verify on the integrated issue. Use only attributed synthetic controls or independently written paraphrases. No live queries. Archive discovery and network import are in 0012, multi-version case B in 0016.

## Circular extraction

Unit 1 passed focused review on claims-r6/ with no outstanding findings. Two extensions after rounds 3 and 5 supplied fresh authors. Controls for C01–C04 now include exact numeric suffixes, quoted comparisons across lines, plural list and quantity boundaries, and a comparison linking to another numbered reference. The parser is bounded. An arbitrary adjective cannot end a citation list. Trigger date conflicts, frame and unit checks, cutoff-specific alternatives and bounded materialization are covered. See claims-r1/ through claims-r5/ for findings and corrections. Tests reproduced the original errors. cargo test --locked --offline --test circulars --test core --test correlation passed 11, 6 and 7 cases, with 9 SQLite module and 6 integration cases checked earlier. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and npm run lint passed. Commit 41c6fba incorporated separate npm policy work. The snapshot comparison confirmed the reviewed Rust content did not change.

## Persistent workspace

Server and browser passed round 3 on workspace-r3/. R1 found loss of old links when the latest file failed, stale reads, missed process exit and missing trigger dates. R2 caught a damaged file larger than the combined input cap and disabled reimport when all revisions were affected. W1–W5 resolved. W6 at src/web/workspace.ts:384–385 now points to the saved link after a recovery attempt at the limit. The limit still applies to an extra receipt. The missing launch target, stale reads, dated triggers, failed recovery and process exit were reproduced before correction. npm run start served an empty temporary database on 4173. npm run lint, npm run build and node scripts/rust-ui.mjs workspace-tests passed after the final wording change, including 1280 by 800 and 390 by 844, a restarted server, missing or damaged evidence and a corrupted 32 MiB membership. Screenshots of both the empty and evidence views were inspected at both sizes.

## Deferred

None.

## Stand

Accepted after both independent reviews closed. npm run verify passed on 41c6fba plus the shared working tree (accept-verify.log), including formatting and lint, 52 regular Rust tests, one compile-fail example, two separately run local image cases, 65 Vitest tests, 13 Playwright cases, 132 TIME1 views and the new workspace checks. Both viewport sizes passed file import, source inspection and restart on disposable databases. No required check skipped. No production data or live network used. Bounded text extraction can leave unsupported clauses unresolved. The active mode is local receipt time. Number import, provider searches and cross-version selection remain separate issues.
