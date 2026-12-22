# ISSUE-0031 · Recorded reception and archive polling

## Scope and anchors

[Register](../../../PROJECT_PLAN.md#task-register) line 99. [Recorded replay](../ISSUE-0030/kontext.md#acceptance) passed on 47383b0. All 15 committed file hashes matched the final snapshot. Private archive checksums passed locally. No contemporaneous stream receipt for those Notices is known.

Use the [source contract](../../data-sources.md#discovery-and-resumption) lines 13–45, [strict clocks](../../event-correlation.md#what-was-knowable) lines 7–16, [prefix selection](../../architecture.md#q1--open-an-event-at-a-cutoff), [TIME1 and DATA1](../../acceptance.md#integrity-and-operations), [exact receipts](../ISSUE-0028/kontext.md#verification) and [offline protocol](../ISSUE-0027/protocol.md). In crates/replay-evidence/src see adapters/recording/mod.rs:69–178, app/recording.rs:16–51,157–278, adapters/circulars/mod.rs:244, app/gcn.rs:125–175 and core/time.rs:82–108.

Counterexamples on 47383b0. An archive page naming a document or a failed poll is not receipt of its bytes. Matching a later correction by ID alone manufactures a latency. Comparing a WXT broker timestamp with local archive retrieval invents a historical reception. A future retry cannot close an earlier gap.

One offline unit. Compare a frozen reception recording with independently recorded archive polling at the same inclusive cutoff and on the same clock. Match exact editions within topic. Measure the signed difference between first eligible receipts with continuous TAI arithmetic. Keep missing counterparts, recording gaps and archive failures distinct from measurements. Do not claim completeness or a scientific lead. Use only synthetic public controls and keep all private material local. No network, new capture, scoring, persistence or ISSUE-0032 work.

## User guide

From the repository root with dependencies already fetched, run the synthetic control.

```sh
cargo run --locked --offline --manifest-path crates/replay-evidence/Cargo.toml --bin recording -- --compare fixtures/recording-synthetic.json fixtures/polling-synthetic.json 2025-01-02T03:04:05Z
```

The first input follows the [recording guide](../ISSUE-0030/kontext.md#user-guide). The second is a JSON object with `mode` and `polls`. Both inputs must use the same mode and clock. Supply independent histories with comparable clock readings. The command trusts these inputs and cannot authenticate them. Each poll has `requestedAt`, `topic` and `scope`. Circular `page` scope requires an integer `page` from 1 to 4294967295. For either topic, `document` requires a decimal string `id` and optionally a decimal string `version`. Each of these strings contains 1–128 ASCII digits. Preserve leading zeros. WXT also supports `archive` scope for a batch.

Omit `result` for pending work. Otherwise give its `receivedAt` in strict mode or `scheduledAt` in synthetic mode and a `status` of `failed`, `partial`, `empty` or `success`. Only successful document or archive results supply exact UTF-8 message strings in `payloads` (one for a document, one or more for a batch). A successful index page establishes no document receipt. A bounded response with more pages can supply usable messages with `hasMore` set to true. Use `partial` for an incomplete attempt without usable messages.

Use RFC 3339 with a known offset for the request, receipt, schedule and optional inclusive cutoff. Times must be exactly representable in integer nanoseconds. The pinned UTC table covers 1972-01-01 inclusive through 2027-06-28 exclusive. Requests after it are excluded and results after it remain pending. Without a cutoff the bounded inputs are used. Each input is limited to 16 MiB and output to 4 MiB. Allow up to 4096 polls and 4096 eligible archive messages. The recording guide gives the remaining recording limits.

The JSON output retains polling outcomes in `archive` and recording batches and gaps in `recording`. Editions match by topic and exact edition digest. For each match in `latencies`, `archiveMinusRecordingNs` is the first eligible archive receipt minus the first recorded receipt in continuous TAI nanoseconds, written as a decimal string. A positive value means the recorded receipt was earlier. Missing counterparts remain in `unmatched` without a latency. Failures, partial results, pagination and recording gaps remain evidence of limitations. These inputs cannot establish completeness or a scientific lead. The command uses local files without network or live capture.

## Verification

The original CLI failed the comparison control in compare-red-r1.log. With the new command the Circular poll is still pending at 03:04:05. At 03:04:06 its response yields +5 seconds. The two WXT revisions yield +3 and −1 seconds. All three are synthetic. The following command passed 65 tests in compare-focused-r1.log. `cargo fmt --check`, Clippy with `--all-targets -- -D warnings`, and `npm run lint` passed.

```sh
cargo test --manifest-path crates/replay-evidence/Cargo.toml --locked --offline --target-dir .local/rust-test-target --test recording --test circulars --test gcn_archive --test gcn_import --test time --test lead
```

A private CLI check followed 27 successful checksum checks. One documented complete retrieval had `hasMore=true`. Before receipt only the request was visible. At receipt three WXT Notices appeared unmatched, with no latency because no independent stream was available. No network was used.

The independent review confirmed the three synthetic differences, both signs of a one-nanosecond difference at a leap second, overlapping requests, conflicts and isolation of five malformed future responses. R1-01 clarified the page, token and timestamp limits in the guide.

## Acceptance

The full offline `npm run verify` passed on 47383b0 plus the eleven files in verify-input/. All file hashes matched before and after the run. The existing CI setup provided Node 26.15.1, npm 11.21.3 in strict script mode, Rust 1.100.1 MSVC and Chromium. `npm ls --depth=0` and `cargo fetch --locked --offline` passed.

The run passed 210 Rust tests including the three separately enabled private ZTF and IRSA checks, 65 Vitest tests, 31 Playwright tests and both Rust browser and workspace suites. TIME1 covered 132 cold schedules across two viewports. No required check was skipped. See verify.log. No live observation service was queried. The public polling fixture is entirely synthetic. The private check supports no claim about historical latency.

## Vertagt

None.

## Stand

Round 1 closed on 47383b0. Snapshot comparison-r1/. R1-01 applied. No open findings. See findings.md, fixes.md and fix.diff. Accepted on 47383b0 plus verify-input/. Only the register and this record changed after the full run. Final snapshot in commit-r1/. ISSUE-0032 remains unstarted.
