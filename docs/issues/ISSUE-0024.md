# ISSUE-0024 · Make Rust ownership and failure handling explicit

## Goal and user value

Reduce avoidable copies and make infallible assumptions explicit in the Rust evidence library while preserving observed results.

## Prerequisites and context

ISSUE-0005 and ISSUE-0011 are complete. ISSUE-0016 is outside this issue. Follow the existing evidence and replay contracts in [acceptance](../acceptance.md) and [architecture](../architecture.md). Paths below are relative to `crates/replay-evidence/`. A point-in-time scan found most `unwrap` calls in test code. Recheck the current source before editing because concurrent work may move the anchors below.

## Scope

Inspect `.clone()` and `.unwrap()` calls in production code and distinguish them from control programs, tests and compile-fail examples. Prefer borrowing or moving values and use explicit matching or error propagation when an operation can fail. Retain clones needed for independent owned values and inexpensive iterator clones when justified. Blindly replacing `clone` with `to_owned`, replacing `unwrap` with `expect`, or swallowing errors does not satisfy this issue. Do not introduce fallback values to mask errors, unsafe code, lint exemptions or numeric reduction quotas.

## Expected changes

In `src/core/position.rs` `right_ascension`, remove the direct unwrap while retaining the decimal validation and sign semantics. The split currently guarantees an element, so this is not a reported crash. In `src/core/reports.rs` `discrepancies`, remove the direct unwrap while preserving the requirement for exactly one event, never selecting an arbitrary first match. The existing uniqueness check guards this unwrap.

Remove unnecessary string copies when checking marker IDs in `decode_samples` in `src/adapters/case_a/ztf.rs` and building claims in `Circulars::extract` in `src/adapters/circulars/mod.rs`. Preserve ordering, rejection behavior, serialized evidence and independence of historical results. Record the ownership reason for retained calls at the examined boundaries.

Review fixture setup and teardown in `tests/support/scratch.rs`, including `Scratch::drop` during unwinding, and `examples/browser_controls.rs` for useful failure handling and actionable diagnostics. Preserve observable failure signals. Do not rewrite tests wholesale or weaken assertions. Keep control programs and compile-fail examples separate from production code when reporting findings. New architecture and unrelated implementation are out of scope.

## Automated acceptance

- Reject right ascension `-1e-500` and map `-0e500` and `36e1` to zero.
- Exercise discrepancy selection in the determined scope with no event, one event and multiple distinct event IDs, ensuring only a unique event is selected.
- Verify that duplicate marker IDs `"M"` and `" M "` or the reserved ID `"EP260321a"` disable only the optional layer. A valid padded `" M-0 "` must appear as `"M-0"`.
- For an event reading, check that both `Claim.event` and `detail.target` retain the target. For a different kind with a target, only `detail.target` carries it. Check that later inputs leave earlier replay results unchanged.
- Reuse existing counterexamples and extend behavioral tests only where coverage is missing. Run the relevant Rust tests and `npm run verify` on the final implementation. Record commands, outcomes, failures and any skipped checks.

## Critical review

A copy can represent an independent historical value rather than waste. A replacement must preserve its lifetime and meaning. Cleanup failures must not hide an earlier test failure or silently change the intended failure signal.

## Completion and handoff

Report the calls changed and the reasons for material retained calls, the counterexamples and actual verification evidence. Update the register after acceptance. Revert only this issue's changes if rollback is needed and check later dependencies first.
