# ISSUE-0015 · Display the verified IRSA packets

## Anchors

- PROJECT_PLAN.md:70, [0013](../ISSUE-0013/kontext.md#stand), [0014](../ISSUE-0014/kontext.md#direct-irsa-qualification). Both local archives match the byte lengths and SHA-256 values in [irsa.json](../ISSUE-0014/irsa.json) on 83031e6. Use the same offline Rust verifier as [qualification](../ISSUE-0014/qualification.md). Keep all provider bytes and previews private.
- [Binding](../../data-sources.md#image-binding), [A4](../../acceptance.md#case-a), [C14](../../acceptance.md#case-c) and [time](../../event-correlation.md#what-was-knowable). Preserve the two independent identities and three kinds, actual retrieval times, packet, exposure and reference data, native and rendered digests, unknown historical availability and independent stretches. A March 26 PNG or archive can be valid yet wrong on March 22. An exact ID alone cannot rescue a different JD, band or ambiguous match. The packet JD and the frozen response have different decimal spellings.
- [View contract](../../architecture.md#adr-005--publish-only-complete-revisions), [limits](../../architecture.md#adr-006--operations-and-recovery) and [navigation](../../sky-map-and-replay.md#one-view-at-a-time). Recheck eligibility on every read. No stale cache, default latest, unqualified provider fallback or public image assets.
- In the Rust crate see src/adapters/case_a/irsa.rs:267, examples/browser/view.rs:191, src/core/media.rs:54 and src/adapters/case_a/media.rs:63. Keep the separately labelled synthetic delivery schedule and actual capture distinct. Exercise selection, missing or swapped archives, corruption, warm rewind and both browser sizes.

## Verification

Use the targeted Rust packet and browser checks, cargo fmt, Clippy on all targets with warnings denied, npm run lint and the offline npm run verify chain in .github/workflows/verify.yml.

Targeted `cargo test --locked --offline --lib --test browser -- --include-ignored irsa ztf` passed 12 tests. Chromium replay and rewind passed at desktop and mobile sizes with six verified images and with the private archives absent. Rust formatting, Clippy on all targets with warnings denied, npm lint and build passed. An initial isolated build without the crate fixtures failed. It passed after the fixtures were included. Running `cargo run --locked --offline --example qualify_ztf` again verified both archives.

## Independent review

In round 1, removing the detection from a Science link selected the later exposure. Removing the revision opened the currently installed data. A shifted measurement still passed the packet checks and the source label credited IRSA before delivery. The browser now validates the selection and process revision, separates Fink measurements and IRSA images, and checks both coordinates against the Avro doubles and exact frozen decimals. The targeted checks failed before correction and passed afterwards.

Round 2 confirmed those four fixes. An obsolete viewport could still replace a requested image with three thumbnails from the latest exposure. Rejected links now clear the selection before rendering or saving. Round 3 independently rejected 16 invalid links in Chromium and restored the correct earlier Science digest on Back. No findings remain. The first isolated image-free browser rerun used a stale executable and failed the bundle comparison. A separate Cargo target fixed the isolation. Both viewport sizes passed with six local images and with none.

## Vertagt

None.

## Stand

Technical acceptance on 83031e6 plus this change. Initial setup passed with Node 26.15.1, strict npm scripts, npm ci, Rust 1.100.1 MSVC with rustfmt and Clippy, cargo fetch --locked and Chromium. Round 3 closed at packet-r3/ after confirming H2 resolved. Findings and correction diffs in packet-r1/ and packet-r2/. Manifest matched. The offline `npm run verify` chain passed on packet-input/ with matching manifests before and after the run. It covered cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, cargo test --locked --offline, 171 Rust tests including the doctest and three separately enabled private tests, 65 Vitest tests, 24 Playwright tests, 132 TIME1 cold views and the browser and workspace suites. All six IRSA previews matched their rendered digests at both sizes. No required check skipped.

Only this record and the register changed for closure (packet-commit/). The real image evidence is local to the explicit replay mode. Revisions last one process. No live retrieval, historical availability claim, workspace image import or image distribution. ISSUE-0012 and ISSUE-0018 already have acceptance evidence. The IERS table and SOFA references are available for ISSUE-0019.
