# ISSUE-0019 · Time evidence in replay

## Anchors

- PROJECT_PLAN.md:74 and the accepted [archive imports](../ISSUE-0012/kontext.md#stand), [verified images](../ISSUE-0015/kontext.md#stand) and [event views](../ISSUE-0018/kontext.md#stand). [Clean Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50685502168) passed on 14a93b4 without private images.
- [What was knowable](../../event-correlation.md#what-was-knowable), [TIME1](../../acceptance.md#integrity-and-operations), [B1–B2](../../acceptance.md#case-b), [Q1](../../architecture.md#q1--open-an-event-at-a-cutoff), [navigation](../../sky-map-and-replay.md#one-view-at-a-time). Use an inclusive upper bound for each exact version. Unknown availability cannot authorize a strict view. An exposure axis cannot advance knowledge. Keep archive bias, inference and gaps visible. No lead scoring in reconstruction.
- [IERS Bulletin 72 table](https://hpiers.obspm.fr/iers/bul/bulc/Leap_Second.dat) retrieved 2026-12-20, SHA-256 `6cb6f5d4b819f2e568e25db4b0b26d89dedf031fdffb18bc94d40f4e94e268d7`, expires 2027-06-28. Compare against [IAU SOFA Time Scale and Calendar Tools, revision 1.63](https://www.iausofa.org/s/sofa_ts_c.pdf#page=29) including 2006-01-15 21:24:37.5 UTC and 21:25:10.5 TAI. UTC 2016-12-31 23:59:60 and the following midnight must remain distinct. A binary JD can lose the difference between adjacent source decimals.
- Rust paths relative to crates/replay-evidence. src/core/mod.rs:19,94,226, src/adapters/mod.rs:249, src/adapters/case_a/media.rs:56, src/core/correlation.rs and src/core/lookup/evaluate.rs:241. The frozen measurement has an explicit UTC assumption. Live Fink JD has no verified scale.
- examples/browser/view.rs:98,404, src/web/navigation.ts:4, src/web/main.ts:296 and the [synthetic controls](../ISSUE-0009/kontext.md#stand). A measured March exposure or a later IRSA capture cannot place pixels in a strict March history.
- examples/workspace/events.rs:97, src/adapters/sqlite/events.rs:87, src/adapters/circulars/mod.rs:119, case_b.rs:78. Late v1, an edit with the old creation date, a later group hint and a future lookup must not change earlier results. Keep receipt and publication provenance separate.

## Units

1. Rust conversions and closed time bounds. Pin the offset data, use continuous integer TAI for comparisons, preserve source precision, and exercise the conversion on Case A.
2. Select the eligible Case A prefix by replay mode and project it through the API, map, timeline, detail, imagery and navigation. Retain the isolated synthetic controls.
3. Apply the clocks to pinned workspace data and its browser paths. Check revisions, independently dated evidence, lookups, event lists, decisions and visits. Verify TIME1 and the integrated issue before acceptance.

## Verification

Use focused Rust and browser tests and the offline Verify chain for each stable unit. Include the two private image packages locally. Keep all source bytes private.

### Unit 1

The two matching paths attached 2016-12-31 23:59:59.750 UTC to the next midnight before correction. Both regression controls now pass. src/core/time.rs converts UTC and explicitly scaled JD or MJD to continuous TAI nanoseconds. It retains the original fractional text (up to 23 digits), rounding convention and conversion version. Coverage begins at 1972-01-01 UTC and excludes 2027-06-28 UTC. All 28 transitions and initial offsets were checked against the pinned source. No scale is assigned to live Fink measurements.

`cargo test --locked --offline --test time --test core --test correlation --test fink --test browser` passed 38 regular tests. The three separately enabled private IRSA and ZTF checks passed. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and npm run lint passed.

## Vertagt

None.

## Stand

Unit 1 on 14a93b4. Round 1 closed without blockers. Snapshot time-r1/ matched. T1–T3 resolved as recorded in time-r1/findings.md. Exact fixture UTC values are checked before normalization. Whole leap seconds and bin completion use TAI. Regression tests failed first, then 68 regular and three private Rust tests and quick checks passed. Offline npm run verify passed with unchanged inputs at time-input/. All 175 Cargo tests including private checks and doctest, 65 Vitest tests, 24 Playwright tests and the replay and workspace harnesses passed. Only this record changed for time-commit/. Next start unit 2. Unit 3 remains open.
