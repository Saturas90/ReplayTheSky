# Offline availability and lead protocol

Apply [acceptance](../../acceptance.md#evaluation-after-b) and the [strict clocks](../../event-correlation.md#what-was-knowable) to compare reproducible proposals with independently adjudicated public claims. Discovery and historical knowledge are outside scope.

## Freeze before the run

Before testing freeze a manifest with rules and versions, K, display order and boundary tie handling, search horizon, corpus, source coverage, matching unit, UTC observation window, grouping by complete episode including aliases, related reports and reused source histories. Identify holdouts, covered negatives and development cases. Include parameters, extraction and conversion versions, receipts and exact editions with payload and request scope. Record provenance, corrections, disagreement, confidence and unknown labels.

For each edition retain its public release interval or capture and first successful local receipt, including request and response where applicable. Each revision and payload needs distinct identity and evidence. Verify availability and the explicit public claim separately. Exclude unknown scales, ambiguous dates, unbounded availability and missing edition evidence. Observation time cannot establish availability. Use the upper bound for eligibility, inclusive at the cutoff. A verified public capture within a release interval narrows its upper bound for availability and the statement. A capture before the interval cannot establish public eligibility.

## Reproduce and adjudicate

The caller verifies chronology before the trial. Sweep eligible change instants in order and batch simultaneous facts. Evaluate the frozen rules at each prefix and retain every evidenced positive decision for each exact episode–candidate pair, including all input editions and scoped search responses on which it depends. Reproduce each decision at its actual prefix, never merely move it to a later availability time. Require every input to be eligible on the selected strict public or strict received clock at that decision. Count the pair once at its first eligible proposal.

Independently adjudicate the earliest explicit public claim of the same association across covered sources and aliases. An observation name need not assert an association. Supply all matching claims and exact editions, including uncertain or undated claims. A claim without an evidenced release censors the comparison, even when its only public capture is after the cutoff. Ignore a reference whose release interval begins after the cutoff. Compute the first mention interval by taking the minimum of the earliest bounds and the minimum of the latest bounds separately. If this interval extends past the cutoff, publication by the cutoff remains unknown. A later uncertain claim cannot erase an established first mention. Subtract the first eligible proposal from the first mention interval on the continuous TAI timeline using the pinned conversion table. Report the resulting signed interval at its evidenced precision.

Record coverage and exclusions, including development, unadjudicated pairs, incomplete coverage, missed proposals, unavailable inputs and unknown publication dates. Synthetic and reconstruction clocks cannot score lead. Report both bounds, distribution, median and positive count for adequately covered matches as specified in acceptance. ISSUE-0028 covers evidence capture and ISSUE-0037 statistical evaluation.

## Offline controls

From `crates/replay-evidence`, run `cargo test --locked --offline --test lead`. These controls provide no A/B measurement or study results. The numerical examples use an invented pair and are arithmetic controls, including the Case B edition timestamps, with no measurement of Case B.

- Case A has no strict candidate at its cutoff. Development cases are excluded.
- The corrected edition requires its own bound. Public eligibility yields 403.776 seconds and received eligibility yields -300 seconds. A missing receipt leaves the input unavailable.
- A rounded time rejects a proposal before its full availability interval. Replay at its upper bound yields -1 to 0 seconds. Overlapping claims yield -1 to -0.5 seconds using separate minima. A verified capture inside the interval yields -0.5 to 0 seconds. A missing search response makes inputs unavailable.
- The leap-second control yields 2 seconds across UTC midnight, stable under reordering and repeats.
