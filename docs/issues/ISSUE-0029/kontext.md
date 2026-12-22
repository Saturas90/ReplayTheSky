# ISSUE-0029 · Capture gaps and failures

## Scope and anchors

[Register](../../../PROJECT_PLAN.md#task-register) line 97. [Exact receipts](../ISSUE-0028/kontext.md#acceptance) passed on 956e9bc. Apply [recovery and publication](../../architecture.md#adr-005--publish-only-complete-revisions), [operational evidence](../../architecture.md#q2--explain-one-association), [GCN](../../data-sources.md#discovery-and-resumption), [Fink](../../data-sources.md#fink-science-portal-and-ztf), [strict clocks](../../event-correlation.md#what-was-knowable), [frozen inputs](../ISSUE-0027/protocol.md), C10 and [DB1](../../acceptance.md#integrity-and-operations).

Counterexamples on 956e9bc. Interrupt a lookup after its durable start and before its first publication. On restart the saved cutoff defaults to the start, which the workspace labels as received. A timeout disappears from the filtered receipt list and can resemble no attempt. A later successful retry must leave the older pin incomplete. A partially captured GCN action can have a valid revision while its remaining requests are unfinished.

Work on one offline unit. Keep usable responses identifiable alongside gaps and bounded failure reasons, without promoting failures to available evidence. Distinguish request completion from survey coverage. Keep the current GCN checkpoint outside historical replay and never infer missing times. Reading a saved state must make no requests or implicit progress. Exclude automatic replay, new providers, network access and scoring changes.

In crates/replay-evidence/src see adapters/sqlite/evidence.rs:113, adapters/sqlite/sync/mod.rs:351, app/sync.rs:179, adapters/sqlite/gcn/journal.rs:426 and gcn/schedule.rs:273. See src/web/workspace-fink.ts:133, workspace-gcn.ts:209 and the SQLite restart and workspace tests.

## Verification

In the workspace, open GCN to inspect the current checkpoint and any published reports. For Fink, open a saved lookup and inspect the summary, missing pages and failed attempts. A successful retry can close a gap while preserving the failed attempt. The original handle keeps its own cutoff. Only usable responses can date proposal inputs. The [source contract](../../data-sources.md#fink-science-portal-and-ztf) explains the separate clocks.

The initial regression in `red-start.log` showed a missing response labelled with its start time. After correction, `cargo test --manifest-path crates/replay-evidence/Cargo.toml --locked --offline --target-dir .local/rust-test-target --test gcn_import --test fink_sync --test lead --test events --test assessment --lib` passed 111 tests with one private ZTF test reserved for full verification. The interruption control exits a child process before page one or page two and reopens SQLite. The quick checks passed with `cargo fmt --check`, `cargo clippy --locked --offline --all-targets -- -D warnings` and root `npm run lint`. `npm run build` and `node scripts/rust-ui.mjs workspace-tests` passed with 13 workspace checks. No live provider was queried.

## Review corrections

Round 1 found that a truncated empty page could date a proposal. The regression in `red-empty-r2.log` returned `NoMention` instead of `UnavailableInputs`. R1 now keeps empty continuing or truncated pages separate from usable responses on both strict clocks. Valid rows on a partial page remain usable. R2 labels individual empty pages by request and page number. R3 clarifies the optional receipt in the [guide](../../ui-demo.md). The same focused Cargo command without `--test gcn_import` passed 86 tests. Quick checks, build and 13 workspace checks passed again.

Round 2 confirmed all three corrections. The reviewer reran the interruption and page eligibility controls successfully after correcting an invalid Cargo filter invocation that ran no tests. R4 clarified two Rust comments on empty pages and the cutoff. No extra data copies are needed for the lookup summary. It moves the plan, queries and attempts and borrows the decoded pages.

## Acceptance

The full offline `npm run verify` passed on 956e9bc plus the 19 files in `verify-input/`. The snapshot matched before and after the run. Node 26.15.1, npm 11.21.3 with strict script policy, Rust 1.100.1 MSVC and the installed Chromium used the existing locked setup. `npm ls --depth=0` and `cargo fetch --locked --offline` passed.

All 197 Rust tests passed including the three separately enabled private ZTF and IRSA checks and the doctest. The run also passed 65 Vitest tests, 31 Playwright tests, both browser and workspace suites, 132 cold TIME1 schedules and six IRSA previews per viewport. No required check was skipped. The browser checked the initial handle, a missing history page, a successful retry and the GCN checkpoint on both viewports. It checked the empty page label on a cone. A history ending with an empty page after earlier hits was outside the scripted browser cases. Transport was controlled throughout. No live service or new data source was used.

## Vertagt

None.

## Stand

ISSUE-0029 technically accepted on 956e9bc plus the verified changes. Round 2 closed on `capture-r2/` with no open findings. See each round’s `findings.md`, `fixes.md` and `fix.diff`, and the final `verify.log`. Only the register and this record changed after verification. Final pre-commit snapshot in `commit-r2/`. Next, check recording availability before promoting ISSUE-0030.
