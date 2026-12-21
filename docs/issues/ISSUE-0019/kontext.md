# ISSUE-0019 · Time evidence in replay

## Anchors

- PROJECT_PLAN.md:74 and the accepted [archive imports](../ISSUE-0012/kontext.md#stand), [verified images](../ISSUE-0015/kontext.md#stand) and [event views](../ISSUE-0018/kontext.md#stand). [Clean Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50685502168) passed on 14a93b4 without private images.
- [What was knowable](../../event-correlation.md#what-was-knowable), [TIME1](../../acceptance.md#integrity-and-operations), [B1–B2](../../acceptance.md#case-b), [Q1](../../architecture.md#q1--open-an-event-at-a-cutoff), [navigation](../../sky-map-and-replay.md#one-view-at-a-time). Apply inclusive version bounds and exclude unknown availability from strict views.
- [IERS Bulletin 72 table](https://hpiers.obspm.fr/iers/bul/bulc/Leap_Second.dat) retrieved 2026-12-20, SHA-256 `6cb6f5d4b819f2e568e25db4b0b26d89dedf031fdffb18bc94d40f4e94e268d7`, expires 2027-06-28. Compare against [IAU SOFA Time Scale and Calendar Tools, revision 1.63](https://www.iausofa.org/s/sofa_ts_c.pdf#page=29) including 2006-01-15 21:24:37.5 UTC and 21:25:10.5 TAI.

## Verification

The local offline checks include both private image packages.

### Unit 1

The two matching paths attached 2016-12-31 23:59:59.750 UTC to the next midnight before correction. Both regression controls now pass. src/core/time.rs converts UTC and explicitly scaled JD or MJD to continuous TAI nanoseconds. It retains the original fractional text (up to 23 digits), rounding convention and conversion version. Coverage begins at 1972-01-01 UTC and excludes 2027-06-28 UTC. All 28 transitions and initial offsets were checked against the pinned source. No scale is assigned to live Fink measurements.

`cargo test --locked --offline --test time --test core --test correlation --test fink --test browser` passed 38 regular tests. The three separately enabled private IRSA and ZTF checks passed. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings and npm run lint passed.

Unit 1 on 14a93b4. Round 1 closed without blockers. Snapshot time-r1/ matched. T1–T3 resolved as recorded in time-r1/findings.md. Exact fixture UTC values are checked before normalization. Whole leap seconds and bin completion use TAI. Regression tests failed first, then 68 regular and three private Rust tests and quick checks passed. Offline npm run verify passed with unchanged inputs at time-input/. All 175 Cargo tests including private checks and doctest, 65 Vitest tests, 24 Playwright tests and the replay and workspace harnesses passed. [Windows CI](https://github.com/Saturas90/ReplayTheSky/actions/runs/50690074125) passed on 584bcca.

### Unit 2

On 2026-12-20 the bounded anonymous JSON checks for [44068](https://gcn.nasa.gov/circulars/44068.json), [44075](https://gcn.nasa.gov/circulars/44075.json) and [44084](https://gcn.nasa.gov/circulars/44084.json) returned HTTP 200. The respective createdOn values were 1774098103196, 1774153952742 and 1774220780415. None supplied a version or edit time. Each /1.json variant returned HTTP 404. The [archive](https://gcn.nasa.gov/docs/circulars/archive) records original distribution but the [current URL](https://gcn.nasa.gov/docs/circulars/corrections) follows the latest version. Only publication notices have independent dates in March. Neither the paraphrases nor measurements have proven March receipts. Retain these limits in strict views. Use the explicitly labelled archive reconstruction for inferred content and the isolated synthetic schedule for the demo.

At 584bcca the initial request failed with BadQuery and a pause test timed out. After correction 32 regular and three private Rust tests, 27 Playwright tests, 132 cold TIME1 views and quick checks passed. Both review snapshots matched. H1–H2 and M1–M3 were addressed per replay-r1/findings.md. Four browser and two Rust regressions failed first. Round 2 confirmed all five fixes. M4, M5, N1 and N2 were corrected per replay-r2/findings.md, covering both table bounds, fractional displays and inconsistent replies. All targeted checks and 31 Playwright tests passed. Offline npm run verify passed with unchanged replay-input/ on 584bcca plus the integrated unit (178 Cargo including private tests, 65 Vitest, 31 Playwright, 132 TIME1 cold views and browser and workspace suites). [Windows CI](https://github.com/Saturas90/ReplayTheSky/actions/runs/50698499175) passed on 05cea5c.

### Unit 3

The first new clock request returned 400 instead of 200 and a Fink test failed to compile during development. After correction, cargo test --locked --offline with the assessment, circulars, events, fink, fink_sync, gcn_import, reconciliation, sqlite and time targets passed 124 tests. cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, npm run lint, npm run build and node scripts/rust-ui.mjs workspace-tests passed (13 scenarios including both viewport sizes). GCN responses were controlled, with no live workspace requests.

Rounds 1 and 2 matched their snapshots. W1–W8 then W7–W12 were addressed in workspace-r1/ and workspace-r2/ (findings.md and fix.diff). Eight and six Rust counterexamples respectively and both browser counterchecks failed first. Then 145 and 146 Rust tests (one private test reserved for full verification), 13 workspace scenarios and quick checks passed. Positive public browser replies were controlled. Rust checked changed and removed future files using temporary SQLite.

Round 3 confirmed W7, W8 and W10–W12. In-memory SQL probes with the four migrations and inspection of src/adapters/sqlite/events.rs:133–197 showed that damaged origin metadata can shift the first public receipt past a repeated delivery or substitute a later edition. A changed document number can also hide both intact requests. Check independently recorded origins and deliveries before exclusion or deduplication.

On resumption workspace-r3-handoff/ matched. The new Astra/max author addressed W9, W13 and W14 per workspace-r3/findings.md and workspace-r3-handoff/fix.diff. All three Rust counterexamples failed first. After resolving a borrow error, 147 Rust tests, 13 workspace scenarios and quick checks passed. Private tests reserved for full verification.

Round 4 confirmed W9, W13 and W14. workspace-r4/ matched. W15 and W16 addressed per workspace-r4/findings.md and fix.diff. Both journal counterexamples and the damaged future receipt failed first. Then 147 Rust tests, 13 workspace scenarios and quick checks passed.

Round 5 confirmed W15 and W16. SQL probes and Rust inspection found that a complete journal record copied to another operation can hide the earliest public capture (sqlite/gcn/journal.rs:76–123). A malformed creation time can also block an earlier view despite two later edit bounds (sqlite/events.rs:150).

On resumption workspace-r5-handoff/ matched. W17 and W18 were addressed per workspace-r5/findings.md and workspace-r5-handoff/fix.diff. Both SQLite counterexamples failed first. Then 147 Rust tests including crash recovery, 13 workspace scenarios and quick checks passed.

Round 6 confirmed W17 and W18. workspace-r6/ matched. A fresh Astra/max author addressed W19 and W20 per workspace-r6/findings.md and fix.diff. An initial test filter was invalid. Both corrected SQLite counterchecks failed before the fixes. Then 147 Rust tests including recovery, 13 workspace scenarios and quick checks passed.

## Vertagt

None.

## Stand

ISSUE-0019 accepted on 05cea5c plus unit 3. Round 7 closed the Astra/max review. W19 and W20 confirmed fixed, no blockers. Snapshot workspace-r7/ matched. W21 resolved per workspace-r7/findings.md and fix.diff. Invalid UTF-8 reproduced before correction. Then 147 Rust tests, 13 workspace scenarios and quick checks passed. Offline npm run verify passed with unchanged workspace-input/ (186 Cargo including private checks and doctest, 65 Vitest, 31 Playwright, 132 cold TIME1 views, six verified IRSA images on both screen sizes and the workspace suite). No live service validation in the workspace. Separate the Rust maintenance audit from recovery.
