# ISSUE-0006 · Working demo documentation

## Scope and anchors

- [Ticket](../ISSUE-0006.md#expected-changes) and [register](../../../PROJECT_PLAN.md#task-register). Delivery A is available. Preserve the README goal.
- [Scripts](../../../package.json) and [launcher](../../../scripts/rust-ui.mjs) define the commands. [Browser checks](../../../tests/browser/replay.spec.ts) cover the replay and the no-image state.
- [Case A](../../acceptance.md#case-a), [image binding](../../data-sources.md#image-binding) and [planned interactions](../../sky-map-and-replay.md#guided-replay). A clean checkout has no private cutouts. A screenshot with original ZTF pixels would give readers the wrong expectation.
- Keep personal paths, conversations and private packages out of the documentation. Do not change runtime behavior or acceptance criteria.

## Checks

2026-12-19, Windows, Node 26.5.0, npm 11.17.0, Rust and Cargo 1.100.1. Fresh copy of the non-ignored sources at `ea6debf` plus the uncommitted delivery A work, before separate ISSUE-0007 changes. No private package or `REPLAY_DIR`. The uncommitted demo cannot be reproduced from that commit alone. Dependencies were already cached.

- `npm ci --no-fund --no-audit` installed 141 packages with an esbuild install-script warning. `cargo fetch --locked --manifest-path crates/replay-evidence/Cargo.toml` and `npm exec -- playwright install chromium --only-shell` succeeded.
- The historical Rust and since-removed TypeScript service verification runs each passed 64 Vitest and 10 shared browser tests. Each skipped one image-dependent case. Rust also passed 22 regular tests, a compile-fail test and the additional browser suite including 132 TIME1 views. Checks requiring the private originals were skipped. Local evidence is in `.gate-logs/ISSUE-0006/`.
- `npm run probe -- fixtures/a/position.json` returned GCN/44075/FXT, 149.9287°, 0.4177° and 10″. The position suite passed 35 cases.
- The normal ports were already occupied. Existing `default-demo/launch-smoke.log` covers the Rust start with private cutouts. For this capture, `node` ran the local gate script `screen.mjs` with the freshly built Rust browser on test port 4184. Chromium rendered the normal image-free ZTF schedule at 1440 × 900. No external requests or provider pixels. The first manual check looked for right ascension in the summary after detection. That panel shows separation then. The corrected walkthrough confirmed both pre-detection centres, candidate disappearance and return, one and two points, GCN 44084 and reset. See `walkthrough-final.log`.
- The [screenshot](../../images/rust-demo.png) uses the project's [generated sky](../../../src/web/sky.ts), local controls, Inter under OFL 1.1 and selected facts. Credit the three GCN reports and ZTF via [Fink](https://doc.ztf.fink-broker.org/). Rights to redistribute original cutouts remain unresolved. No raw payloads, private screenshots or external publication.
- `python -X utf8 .gate-logs/ISSUE-0006/check-docs.py` checks links and headings, command names, file sizes and screenshot identity. `git diff --check` covers the changed tracked documents.

## Vertagt

None.

## Stand

Accepted on 2026-12-20. Round 1 closed with no critical or high findings. R1-01 and R1-02 resolved in the guided replay and both walkthroughs. Snapshot `docs-r1/`, report `findings-r1.md`, corrections `fix-r1.diff` and `fixes-r1.md` in the local gate directory. No deferrals. The parallel map changes belong to ISSUE-0007 and remain outside these results.

The local `node` scripts `tabs.mjs` and `pilot.mjs` passed against the isolated Rust build. Tab preserved 08:01 before rewind. Pilot delivery moved from 20″ at 04:34 to 10″ at 04:35. A busy test port delayed the pilot check until the other process exited. The final document check covered 113 local links, 16 named npm scripts, `npm test` and the screenshot.

The [clean Windows verification](https://github.com/Saturas90/ReplayTheSky/actions/runs/50645229622) passed on `b51169a`. The register now records the explicit acceptance. This closure changes documentation only. The original checks and their limits are recorded above.
