# ISSUE-0030 · Recorded GCN replay

## Scope and anchors

[Register](../../../PROJECT_PLAN.md#task-register) line 98 on ef78fdb. [Capture gaps](../ISSUE-0029/kontext.md#acceptance) passed. The private local sample passed its 27 checksum checks. Keep original Notices, receipts, hashes and all derived sample files outside version control.

Apply [GCN versions and discovery](../../data-sources.md#discovery-and-resumption) lines 13–43, [clock isolation](../../event-correlation.md#what-was-knowable) lines 7–16, [prefix selection](../../architecture.md#q1--open-an-event-at-a-cutoff), [TIME1 and DATA1](../../acceptance.md#integrity-and-operations) and the [offline protocol](../ISSUE-0027/protocol.md). In crates/replay-evidence/src see adapters/circulars/mod.rs:49, adapters/circulars/decode.rs:34, adapters/json.rs:59, core/time.rs:232, core/reports.rs:94 and core/position.rs:25.

Counterexamples on ef78fdb. A delayed WXT revision with an older trigger must not mark the earlier payload as disputed before receipt. A redelivery after reconnect must be visible without duplicating scientific evidence or erasing an earlier gap. The same digits can identify a Circular and an unrelated WXT trigger. An archive timestamp cannot stand in for local receipt.

One offline Rust unit. Provide an automatic replay command for an explicit bounded recording, including a public synthetic control. Sweep eligible receipt batches up to an inclusive cutoff. Preserve exact editions, rejected inputs, repeats and gap history. Keep real and synthetic provenance separate. Check the command with private data locally. No live access, polling comparison, scoring, new persistence or changes to the existing workspace.

## User guide

From the repository root, using already fetched dependencies, run the synthetic control.

```sh
cargo run --locked --offline --manifest-path crates/replay-evidence/Cargo.toml --bin recording -- fixtures/recording-synthetic.json 2025-01-02T03:04:05Z
```

The command writes JSON to stdout. The optional RFC 3339 cutoff is inclusive. Without it the whole bounded recording is used. Input is a JSON object with `mode` and `records`. Use `strict-received` with the supplied `receivedAt` local receipt time, or `synthetic-strict-received` with `scheduledAt` for simulated delivery. Strict mode relies on the supplied time and does not authenticate it externally. Keep these provenance classes separate. An archive retrieval establishes local availability only at retrieval.

Each record requires a string `topic`, either `gcn.circulars` or `gcn.notices.einstein_probe.wxt.alert`. A delivery requires `payload` as the exact UTF-8 message in a JSON string. Alternatively `event` is `disconnect` or `reconnect`. Optional `partition` and `offset` are nonnegative integers. An offset requires a partition. Without offsets, offset gaps cannot be established. For each topic and partition a forward jump reports previously unseen offset ranges, including after a rewind. Already observed or reported ranges are excluded. The highest new range is in `gapBefore`, others follow in `additionalGapsBefore` in descending order. They record historical gaps even after backfill. Optional `brokerAt` precedes or equals receipt and `processedAt` follows or equals receipt. Processing after the cutoff is not visible at that cutoff. Missing required envelope fields or invalid envelope values fail the recording. A rejected payload at a valid receipt remains visible. Limits are 16 MiB per recording, 4096 records, 5 MiB per payload and 4 MiB of JSON output.

The WXT decoder supports schema `https://gcn.nasa.gov/schema/v4.1.0/gcn/notices/einstein_probe/wxt/alert.schema.json` with instrument WXT and an `id` array containing one decimal identifier. Optional `record_number` identifies the revision. A missing position is allowed, but an incomplete localization is rejected. Positions and error radius are in degrees. Output keeps coordinates in degrees and converts the radius to arcseconds by multiplying by 3600. The supported fields are `$schema`, `instrument`, `mission`, `id`, `record_number`, `trigger_time`, `ra`, `dec`, `ra_dec_error` (circle only), `containment_probability`, `systematic_included`, `image_energy_range`, `net_count_rate`, `image_snr` and `additional_info`. Other WXT fields, including `event_name`, reject the message. Circular decoding records unknown fields and missing usable information as gaps where applicable. Circular and WXT identifiers have separate namespaces.

WXT edition digests use decoded strings and exact decimal tokens independently of object layout. Circular publication identity follows the [source contract](../../data-sources.md). Receipt batches are filtered by cutoff before conflicts are formed. The final index describes only the selected cutoff. Repeated deliveries remain observable without duplicating scientific evidence. Disconnects, reconnects and offset gaps remain visible. Absence of a gap does not prove completeness. This is bounded offline replay. Live capture and archive-polling comparison are outside this guide.

## Verification

The initial red recording check exposed missing CLI and import. The shape check initially accepted an object-shaped topic. The following focused command subsequently reported 50 passing tests.

```sh
cargo test --manifest-path crates/replay-evidence/Cargo.toml --locked --offline --target-dir .local/rust-test-target --test recording --test circulars --test gcn_import --test time
```

Cargo fmt check, Clippy on all targets with warnings denied, and root npm lint passed.

A private offline check used three real WXT Notices after 27 local checksum checks passed. One microsecond before their common local archive receipt the result was empty. At receipt all three appeared together. Digests, positions, time and absence of invented offsets were checked. The first script accidentally compared a null cutoff to a set cutoff. The script was corrected. This does not establish historical receipt.

Round 1 found that future duplicate payload keys or a long key could invalidate earlier views and that an unrelated id could suppress a Circular. Both failures were reproduced in recording-red-r2.log. Selection now reads the clocks before checking other fields. A lone extra field remains a Circular gap. The correction also moved JSON values, borrowed test rows and updated register status. The 50 focused tests, quick checks and private replay passed again.

Round 2 reproduced a skipped gap on reconnect below a prior maximum, a future malformed Unicode key and closely spaced energy limits in recording-red-r3.log. The corrections track offset ranges, isolate the clock keys and compare decimal limits exactly. The same 50 tests, quick checks and private replay passed. Round 3 closed all findings. Independent probes confirmed 37 gaps in 300 deliveries across six streams, isolation of five malformed future keys and ten energy intervals.

## Acceptance

Offline `npm run verify` passed on the unchanged 15-file snapshot in verify-input/ with Node 26.15.1, npm 11.21.3 in strict script mode, Rust 1.100.1 MSVC and installed Chromium. `npm ls --depth=0` and `cargo fetch --locked --offline` passed. The run covered 206 Rust tests including the three separately enabled private ZTF and IRSA checks, 65 Vitest tests, 31 Playwright tests and the Rust browser and workspace suites including 132 cold TIME1 schedules. No required check was skipped. No live source was queried. See verify.log.

## Vertagt

None.

## Stand

Round 3 closed on recording-r3/ with no open findings. See findings.md for each round and the first two fixes.md and fix.diff files. Accepted on ef78fdb plus verify-input/. Only Markdown changed after verification. Final snapshot in commit-r3/. ISSUE-0031 remains unstarted.
