# ISSUE-0002 · Decode timed evidence

## Goal and user value

Read frozen source evidence at a synthetic cutoff without losing identifiers.

## Prerequisites and context

ISSUE-0001. Follow [source contracts](../data-sources.md), [timing](../event-correlation.md#what-was-knowable) and [ID1](../acceptance.md#case-c).

## Scope

Add in-memory normalized fixtures and lossless raw synthetic transport. No database or live fetch.

## Expected changes

Place provider decoding in `src/adapters`, pure normalized evidence and cutoff selection in `src/core`, fixtures in `fixtures/a` and boundary tests in `tests/core`. Raw transport retains original bytes and exact decimal identifiers. Receipt is synthetic and separate from publication and measurement times.

Preserve source text, provenance, exact ID strings and synthetic receipt timestamps. Construct snapshots from eligible prefix only and preserve unknown historical availability.

## Automated acceptance

At 04:34 the initial 44068 position exists and 44075 does not. At 04:35 the refined FXT centre 149.9287, 0.4177 and 10 arcsec becomes eligible. Apply [TIME1](../acceptance.md#integrity-and-operations) to this boundary and preserve all evidence without numeric ID loss.

Run `npm test -- tests/core` and `npm run check`. Decode ID1 distinct raw integer tokens exactly. Reject numeric pre-parsed IDs, duplicate JSON keys, fractions and exponents. A repeated delivery must leave the evidence unchanged. At each synthetic boundary remove or replace future inputs and verify unchanged prefix.

## Critical review

JavaScript numeric parsing collapses IDs and a filtered display can still expose future metadata. Test both at the adapter boundary.

## Completion and handoff

Record fixture provenance and results. If rollback is needed, revert only this issue’s changes after checking later dependencies. ISSUE-0003 becomes actionable.
