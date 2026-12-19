# ISSUE-0004 · Open the timed browser case

## Goal and user value

Inspect the frozen case and step through synthetic evidence in a browser.

## Prerequisites and context

ISSUE-0003. Follow [guided replay](../sky-map-and-replay.md#guided-replay) and [UI1](../acceptance.md#browser-and-map).

## Scope

Build the first browser slice with discrete synthetic steps, source text and evidence. Map, playback and observation media remain later work.

## Expected changes

Keep scientific decisions in `src/core`, frozen input in `src/adapters`, the local server under `src/app` and browser interaction under `src/web`. The server exposes only the selected cutoff snapshot. Browser controls select the report and step backward or forward.

Add same-origin offline server, browser bundle, accessible navigation and cutoff-filtered case details. Add the [demo and verification commands](../acceptance.md#commands), provision Chromium during setup and open the demo directly at 04:34 UTC.

## Automated acceptance

At 04:34 select 44068 and see FXT 20 arcsec and WXT 180 arcsec. Step to 04:35 and select 44075 to see its different centre and 10 arcsec radius. At 08:00 inspect the candidate and source, then step back and verify it disappears. Apply [A2](../acceptance.md#case-a) and [TIME1](../acceptance.md#integrity-and-operations).

Run `npm run verify` after `npm ci` and Chromium setup. On desktop and mobile step across A2 boundaries, select reports and inspect sources. Rewind and reload without exposing later evidence. Deny external requests.

## Critical review

Hiding future elements in the DOM still leaks evidence. Compare prefix responses and rendered state after replacing future inputs.

## Completion and handoff

Record setup, commands and limitations. If rollback is needed, revert only this issue’s changes after checking later dependencies. ISSUE-0005 becomes actionable.
