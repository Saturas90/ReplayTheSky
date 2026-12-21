# ISSUE-0023 - Clean release verification

## Anchors

- [Requirements R1 to R7](../../../PROJECT_PLAN.md#commitments), [delivery B](../../../PROJECT_PLAN.md#delivery), [acceptance](../../acceptance.md) and [operating limits](../../architecture.md#adr-006--operations-and-recovery).
- Prerequisites passed hosted verification. [Recovery](https://github.com/Saturas90/ReplayTheSky/actions/runs/50790270940), [clean CI](https://github.com/Saturas90/ReplayTheSky/actions/runs/50643054606), [map guide](https://github.com/Saturas90/ReplayTheSky/actions/runs/50795258463). See the [recovery drill](../../recovery.md#recorded-synthetic-drill), [provisioning](../ISSUE-0021/kontext.md#local-evidence) and [browser trace](../ISSUE-0022/kontext.md#walkthrough-evidence).

## Checks

A build can silently use parent dependencies or local image packages that are missing from the repository. A clean checkout must work without them, show unavailable images and pass the public tests. Separately verify evidence for the private image paths on the same sources. An initial fast view of a tiny demo cannot establish the working performance targets. Compare with the ADR-006 import. Verify installation, CLI, replay, browser and workspace coverage, recovery, provenance and limits. Record gaps without inferring early availability or a lead.

## Unit 1 - Generated output

The [commands](../../acceptance.md#commands) require stable ignores for generated files. On a standalone LF checkout of afbd768, both documented Cargo examples passed but npm run verify failed in Prettier on 221 generated Cargo JSON files. The crate already excludes /target/ from version control. The default npm entry uses a different, ignored build directory and had hidden the failure.

A local Node check using Prettier getFileInfo and ESLint isPathIgnored first exposed both omissions. After the two path rules, the generated metadata and documentation paths were ignored. Four controls in examples, tests, src/target and targeted remained in scope. ESLint reported each unused variable supplied via lintText. npm run lint passed with the Cargo output still in place. No generated files were edited or included in Git.

Unit 1 passed [hosted Verify](https://github.com/Saturas90/ReplayTheSky/actions/runs/50800224534) on c620059. Round 1 on output-r1/ closed without blockers. R1-01 resolved before output-commit/. Offline npm run verify passed with unchanged output-input/, 191 Cargo tests, 65 Vitest tests, 31 Playwright tests and the replay and workspace suites including the private image paths.

## Unit 2 - Release evidence

The follow-up to the [ownership audit](../ISSUE-0025/kontext.md#stand) covered 101 Rust files. Three new test unwraps and no new clones. The concurrent restore assertion must fail on a worker panic. In tests/recovery.rs:140,162 a 64-character fingerprint alone cannot show that this build was identified. A constant of the right length would satisfy the length assertion and could pass a round trip through the same writer and reader. Check the manifest against the build fingerprint and keep the incompatible restore case without extracting the same string twice.

The extended assertion reads the fingerprint supplied by build.rs:46, compares the emitted value to it and verifies its length. cargo test --locked --offline --test recovery passed all three tests before and after the edit, and again in a separate checkout with only that test updated. cargo fmt --check and cargo clippy --locked --offline --all-targets -- -D warnings passed. The final scan counts 88 direct clone calls across all 101 Rust files and 226 direct unwrap calls confined to tests and the compile-fail example.

See the [verification record](verification.md) for the public and local checks, initial failures, measured profile, coverage and scope. The additional offline Rust permutation run compared serialized snapshots and candidate assessments for the six two-epoch inputs, first alone then with a second full set of identical deliveries. The cutoffs were 04:35, 08:00 and 23:10 UTC on 22 March 2026 and 08:00 on 26 March. All 5,760 comparisons matched. The release packaging check found only the [pilot UI capture](../ISSUE-0022/kontext.md#walkthrough-evidence) added to the image and archive inventory since 83031e6. A broken clock evidence anchor found by the documentation check was corrected.

## Local checks

These extra checks ran outside npm run verify. Paths under .local below identify disposable test harnesses in the standalone checkout. They are not shipped commands. The Playwright executable came from node_modules/.bin. All servers used loopback.

- After the 30 s timeout, `playwright.cmd test -g 'replay clocks keep.*1280px' --repeat-each=3 --trace on` passed three times. No change to the test or its budget.
- The initial README launch could not bind the occupied default port. With CASE_A set first to default, then pilot, `playwright.cmd test -c .local/guide.config.mjs` ran each walkthrough on port 4184. The launchers were `node scripts/rust-ui.mjs test-server` and `cargo run --quiet --locked --offline --manifest-path crates/replay-evidence/Cargo.toml --example browser -- --test-port`. Compare the SHA-256 of the field screenshot at 08:00 with the [guide capture](../ISSUE-0022/kontext.md#walkthrough-evidence). No external source link was followed.
- `cargo run --locked --offline --quiet --manifest-path .local/props/Cargo.toml` ran the extra permutation check using the local replay-evidence crate. Recursively swap every delivery into each slot. Compare serialized snapshot and evaluation against the original order at each cutoff, then include a full duplicate set without changing receipt times.
- The debug harness ran `node .local/measure.mjs inspect`, `node .local/measure.mjs 2` and `node .local/measure.mjs 50`. The first step copied the dataset, checked the events response and selected a pinned revision and event. The optimized harness ran `node .local/measure.mjs 50` against a copy restored with `recovery restore <generation> <new-destination>`. Each launched its workspace binary with `--test-gcn <temporary-store> 0`. Time the View reports action through a replacement cutoff field and two animation frames. Require the exact new API cutoff, event heading and input value. The p95 is the 48th sorted time of 50. Resource Timing separates local API time and wait for first response data. The [profile](verification.md#local-performance-profile) includes the setup failures and corrections.

## Vertagt

None.

## Stand

ISSUE-0023 accepted on c620059 plus evidence-commit/. Round 1 closed on evidence-r1/ without blockers. R1-01 and R1-02 resolved per evidence-r1/findings.md and fix.diff. All 175 local links and anchors passed. Final offline npm run verify passed with unchanged evidence-input/ including cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, cargo test --locked --offline, 191 Cargo tests including private controls and the doctest, 65 Vitest tests, 31 Playwright tests, 132 TIME1 schedules and both browser and workspace suites. All six IRSA previews matched at both viewport sizes. No required check skipped on this run. See the [public run and limits](verification.md). Check hosted Verify on the pushed commit and reopen on failure. No further issue is ready.
