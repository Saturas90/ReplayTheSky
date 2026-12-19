# ISSUE-0009 · Controlled replay and navigation

## Anchors

- PROJECT_PLAN.md:64,73–74,84. [MAP2 acceptance](../ISSUE-0008/kontext.md#stand) is recorded. UI2 spans several issues. The last-visit summary and broader filters are in 0018, additional real clocks in 0019.
- docs/sky-map-and-replay.md:15–31, docs/acceptance.md:115,118,122. Play on request, step, pause, skip and announce the interval. Within the knowledge prefix an independent exposure cursor must never unlock another observation. Restore deliberate selections, focus, camera and time with Back.
- src/web/timeline.ts:70–92,172–247,297–386, src/web/main.ts:52–84,208–369,731–734, src/web/map.ts:143–199. Rust crates/replay-evidence/examples/browser/view.rs:93–145,258–355,390–587. Existing pilot and two-epoch inputs, embedded local images and confirmed-cutoff controls.
- tests/browser/replay.spec.ts:77–155,259–384 and crates/replay-evidence/tests/browser/{sky,field,replay}.mjs. Preserve the existing default and pilot behaviour and absence of later evidence.

## Verification

Targeted Rust, lint and Chromium checks. Before acceptance run npm run verify. Exercise the timeline at both browser sizes including late replies, missing links and Back.

## Deferred

None.

## Stand

Accepted for the controlled synthetic replay under delegated technical scope. Rust filters observable exposures inside the confirmed knowledge prefix. Observations and Knowledge show distinct clocks, skip reports elapsed time, and Back restores selection, evidence, focus, filters, map and ruler. Future and nonexistent case links lead to the same sanitized list. The interface recovers through the list with no canvas. Local images are inline and tied to the selected eligible exposure.

The first Rust request failed with BadQuery. Round 1 findings H1, M1, M2 and N1 were resolved with pending-axis locks, search focus, ruler state and clearing of hidden scales. Round 2 H2, H3 and M3 were resolved with automatic window recalculation, retry of pinned links and pausing before a tab change. A temporary TypeScript error was corrected. Round 3 found a second failed-request path and an out-of-range time needle after reversing a drag. Two further rounds were approved with a fresh Astra/xhigh author. No max escalation. Chromium reproduced H4 and M4 on both desktop and phone. They were resolved by repeating the original time request under the same cutoff and following the confirmed time throughout a drag. The fourth review closed without open findings on replay-r4-integrated/. No fifth round.

Both lint commands, six targeted Playwright tests and the pinned and live 503, mismatched cutoff and superseded response checks passed after the final correction. On ea6debf with the combined Rust configuration, npm run verify passed (accept-verify.log). It ran 26 regular Rust tests, one compile-fail example, two local image checks, 65 Vitest and 12 Playwright tests, plus the Rust Chromium journeys at 1280 by 800 and 390 by 844. They cover MAP1, MAP2, playback, exposure steps, history, image failures, both ZTF trios, A6, ID1 and 132 cold TIME1 views. No required check skipped. Both prior issues also passed their then-current gates. Further parallel edits during the gate were documentation only.

The demo uses fixed revision tags for the installed variants. They do not version arbitrary local package changes. Persistent revisions belong to ISSUE-0010. The broader last-visit and event filters belong to 0018, real clock modes to 0019. No live queries, release or publication.
