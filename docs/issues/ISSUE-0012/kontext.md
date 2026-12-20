# ISSUE-0012 · Import chosen GCN numbers and bounded archive windows

## Anchors

- PROJECT_PLAN.md:67 and [0011](../ISSUE-0011/kontext.md#stand). The same Circular decoder and publication must serve files and explicit remote imports. [0016](../ISSUE-0016/kontext.md#stand) resolves eligible versions. Old pins keep their original receipts.
- [Discovery and resumption](../../data-sources.md#discovery-and-resumption) lines 5–23, 35–43 and 79. Decimal IDs, uncertain revision numbers and group hints, validated same-site links, stable overlap, rotating edits, explicit missing versions, failures and last complete window. Never equate adjacency with coverage. Limit ten documents, two archive pages, 10 seconds per request, two retries at most for transient failures. Respect provider delays.
- [DATA1](../../acceptance.md) and [input safety](../../architecture.md#adr-006--operations-and-recovery). Same-origin action, credentials excluded, fixed HTTPS, no redirects, public destinations, bounded transfer and decode. [ADR-004 and ADR-005](../../architecture.md#adr-005--publish-only-complete-revisions) lines 82–112. No network within transactions or from replay. Interrupted work starts again at the head without losing verified receipts or prior revisions.
- crates/replay-evidence/src/adapters/circulars/decode.rs:22, src/app/mod.rs:62 and src/adapters/sqlite/mod.rs:327,417,486. Verify exact number and requested version before publication. docs issues 0013 and 0017 cover the current workspace and Fink actions.

## Observations

On 2026-12-19, [GCN archive guidance](https://gcn.nasa.gov/docs/circulars/archive) and [corrections](https://gcn.nasa.gov/docs/circulars/corrections) were checked. A documentation reader could not open the index query. Bounded curl.exe HTTPS reads with explicit public IPv4, no redirects, identity encoding, ten seconds and 5 MiB returned HTML on pages 1 and 2 of /circulars?page=N&limit=5&view=index. Local sanitized markup samples in structure1.log and markup2.log show ordered list entries, href query and pagination. A bare /circulars/NUMBER pattern found no matches. Preserve only a synthetic equivalent. No live JSON or operational archive ingestion needed for testing.

## Units

1. Rust request types, exact response checks and conservative archive parser with synthetic drift and misdirection controls. The parser supplies IDs only. Construct requests from validated values.
2. Bounded, resumable import through the existing SQLite pipeline, scripted transport, request outcomes, explicit revision gaps, overlap and progress. A new head between pages, a wrong revision and a crash after a successful response must not produce false completeness.
3. Fixed-provider HTTPS and explicit workspace actions to import numbers, discover a bounded recent window, inspect progress and resume. Preserve protected reads, existing operation and saved links.

## Verification

Run cargo test --locked --offline on targeted suites, cargo fmt --check, cargo clippy --locked --offline --all-targets -- -D warnings, npm run lint and targeted workspace tests. Run npm run verify on the integrated issue. Use scripted transports, temporary stores and synthetic markup. Keep delivery C subscriptions and schedule automation separate.

## Archive inputs

src/app/gcn.rs and adapters/circulars/archive.rs bind typed requests to the fixed provider and check the returned version as well as number. The red control exposed a v2 response accepted for v1. Two compile errors in parser types were corrected during development. cargo test --locked --offline --test gcn_archive --test circulars --test fink passed 27 tests. Reviews 1 and 2 found A1–A4. Counterexamples failed before fixes for mismatched areas, competing page markers, extra results and extra navigation. All seven archive tests and quick checks then passed. Round 3 closed with no findings. See archive-r1/ through archive-r3/ and arfix1–2 logs. html5gum 0.9.2 is pinned for HTML tokens. A local probe initially missed the build output path. The rebuilt Cargo harness accepted both current pages before and after each correction, five entries each (arfix2-index.log). This does not establish archive completeness.

## Import recovery

SqliteStore::import_gcn and gcn_progress in adapters/sqlite/gcn/mod.rs use the migration 003-gcn.sql and a checkpointed queue. The first failing controls showed duplicate publication and a retry skipping the requested version. Rounds 1–3 found I1–I8. The fixes cover publication order, integrity checks, durable stop and retry behavior, independent work, gaps and interrupted delivery. Two remaining high recovery cases led to two additional rounds with a fresh Astra/xhigh author.

The red tests reproduced a new receipt being permanently rejected on ordinary restart after corruption of an old file and a lost, already extracted v3 disappearing behind v1. Round 4 closed I2. The remaining I6 case reproduced false completion after valid v3 exceeded the shared budget. Known version identities remain hints after rejection. Only verified publications fill gaps. Round 5 closed I6 without further findings. Cargo tests with --locked --offline passed for gcn_import, sqlite, circulars and the SQLite module (49) after the last fix. Formatting, Clippy and npm run lint passed. See import-r1/ through import-r5/ and ifix1–4 logs.

## Workspace

The HTTPS adapter accepts just the typed GCN requests, with shared limits in adapters/https.rs. Workspace actions require explicit local input and permission to retain results. Round 1 found U1–U6. Both imports now run in one empty store with selectable sources, exact passages and both pins reopened after restart. A separate reader observes a single checkpoint snapshot. The first navigation reproduction blocked on a held request. Only that test and its server were stopped after approval. A second attempt timed out. The bounded red control then exposed a stale partial view after successful completion. The corrected test limits the flow to 15 seconds and releases its route in cleanup. It passed on both sizes.

Round 2 confirmed all six fixes. U7 surfaces the existing tracking limit. The earlier HTTP 503 failed the test. The targeted checks then passed, including disabled actions, keyboard focus, both sizes, format, Clippy, npm run lint and npm run build. See workspace-r1/, workspace-r2/, wfix1 and wfix2 logs. Tests use synthetic replies. No live JSON ingestion or production data.

## Deferred

None.

## Stand

Accepted on e598726 plus the integrated issue. npm run verify passed with no changes to acceptance-input/. It ran 148 regular Rust tests, one compile-fail example, two separately enabled local ZTF tests, 65 Vitest tests, 13 Playwright tests and the Rust browser and workspace suites including 132 TIME1 cold views. No CI workflow was present. The same empty workspace demonstrated file and simulated HTTP import, exact source passage selection, both detail links after restart, partial progress and archive confirmation at 1280×800 and 390×844. No live JSON import or background polling. HTTPS supports public IPv4. See [usage](../../ui-demo.md#local-circular-workspace). Next is ISSUE-0018 for event discovery and changes.
