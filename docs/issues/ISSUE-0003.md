# ISSUE-0003 · Evaluate candidate paths

## Goal and user value

Explain candidate evidence without asserting a physical association.

## Prerequisites and context

ISSUE-0002 and [correlation rules](../event-correlation.md).

## Scope

Implement cone and report mention paths over eligible evidence with reasons and ambiguity. No live search.

## Expected changes

Put deterministic correlation and reason records in `src/core`, consuming only normalized eligible evidence passed by `src/app`. Return each candidate and its evidence origins without collapsing distinct detections.

Use shared geometry, preserve evidence origins and distinguish search, candidate and explicit support.

## Automated acceptance

Before 08:00 the search exists with no optical candidate. At 08:00 the first detection is a candidate at 2.6824 arcsec within 0.01 arcsec. At 23:10 44084 adds report support while the physical interpretation stays open. Apply [A2–A3](../acceptance.md#case-a) and [TIME1](../acceptance.md#integrity-and-operations).

Run `npm test -- tests/core` and `npm run check`. For A3 remove the cone and all local history. Observe the exact object request before delivering an answer. Exercise two cone objects, half-second boundaries, incomplete coverage, duplicate ambiguity and unresolved matches. Run A6 renamed and shuffled inputs.

## Critical review

A hardcoded ID or first match can pass the pilot example. Rename IDs and add a competing detection.

## Completion and handoff

Record tests and decisions. If rollback is needed, revert only this issue’s changes after checking later dependencies. ISSUE-0004 becomes actionable.
