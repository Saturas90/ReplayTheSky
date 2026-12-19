# ISSUE-0005 · Inspect photometry and image states

## Goal and user value

Select an observation and understand its measurements and image availability.

## Prerequisites and context

ISSUE-0004 and [A3–A5](../acceptance.md#case-a).

## Scope

Complete delivery A with a light curve and observation-specific image slots. Show real, permitted and verified local images when supplied. The fallback is required for the bundled selection. Live qualification belongs to ISSUE-0014 and ISSUE-0015.

## Expected changes

Keep matching and observation selection in `src/core`, image and fixture decoding in `src/adapters`, and accessible chart and slots in `src/web`. Preserve exact detection IDs across the response, selection and source URL.

Show bands and uncertainties, selection and source provenance. Bind each Science, Template and Difference slot to the selected observation or show its precise reason.

## Automated acceptance

Select the March 22 g point to see 19.699455 ± 0.175448 mag and its three independently identified slots. Before 08:05 show reasons, after synthetic release show the matching labelled images. At March 26 select the later g point and observe 17.624 ± 0.062343374 mag. Exercise [ID1](../acceptance.md#case-c) through adapter, response, browser selection and `candid=` URL without number loss, plus [TIME1](../acceptance.md#integrity-and-operations).

Run `npm run verify`. Exercise A3 ambiguity, A4 cutoff, wrong or corrupt image and labelled synthetic success, plus A5 two epochs and separate band. Verify offline browser flow at both sizes.

## Critical review

A latest-image fallback can silently show the wrong exposure. Swap epoch bytes and require a visible failure.

## Completion and handoff

Record evidence and limitations. If rollback is needed, revert only this issue’s changes after checking later dependencies. ISSUE-0006, ISSUE-0007, ISSUE-0010, ISSUE-0014 and ISSUE-0021 become actionable.
