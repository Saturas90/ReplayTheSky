# ISSUE-0021 · Clean continuous integration

## Anchors

- PROJECT_PLAN.md:60,76,81–84. ISSUE-0005 is accepted. The preceding ISSUE-0018 check ran the browser, two-epoch fixtures and image-free paths successfully. Local success alone cannot establish a clean CI run.
- [Setup and commands](../../acceptance.md#commands) and [UI checks](../../ui-demo.md#tests). Use Node 26 LTS, the strict npm script policy, locked Rust 2024 dependencies, rustfmt, Clippy and Chromium. Install during setup. Run npm run verify without downloads or live services.
- package.json:6–22, .npmrc:1, scripts/rust-ui.mjs:11–61, playwright.config.ts:3–27. The runner already separates optional private inputs and binds the test server to port 4184. The Windows build uses MSVC.
- Counterexample. An ordinary local checkout can hide missing setup by reusing node_modules, browser binaries, Cargo caches and the private ZTF package. No workflow exists at 691b52a. A fresh checkout must exercise public browser cases and explicitly identify the private skips.

## Unit and checks

Use a read-only GitHub Actions workflow for the existing Rust and browser verification on a clean Windows runner. Provision dependencies before the offline step. Exclude live probes, private files, publishing and deployment. Exercise the same commands from a disposable checkout, inspect the run and record any differences from hosted CI.

## Local evidence

An isolated npm run build first failed without esbuild. A nested checkout alone inherited its parent modules. Cargo metadata --locked --offline failed with no cached chrono. Windows CRLF conversion also failed Prettier, so the checkout preserves LF. The npm policy rejected false. The workflow parsed, npm run lint passed and round 1 found no issues.

On 691b52a plus this issue, the second Windows worktree was isolated from parent modules and started without local data. Setup used Node 26.15.1, npm 11.21.3, strict-allow-scripts=true, npm ci, Rust 1.100.1 MSVC with rustfmt and Clippy, cargo fetch --locked and playwright install chromium with separate caches. With npm and Cargo offline and browser downloads disabled, npm run verify passed 162 Rust tests, a compile-fail example, 65 Vitest tests, 23 Playwright tests, 132 TIME1 schedules and the public demo and workspace checks on both viewports. Two private Rust tests, one Playwright case and the original preview checks were skipped by design. No live probes. These download controls do not isolate the host network.

## Mobile import follow-up

The [first hosted run](https://github.com/Saturas90/ReplayTheSky/actions/runs/50638718968) passed on 203bc7b. A [second run](https://github.com/Saturas90/ReplayTheSky/actions/runs/50640148627) on a documentation-only change timed out on the first mobile event row. Twenty-four immediate imports passed. Delaying publication and the subsequent revision read by 2.7 seconds each reproduced the failure. The store already contained the event. The hosted log did not record individual response times. The test now checks HTTP 201 before the existing row assertion and checks the displayed revision. No retries or timeout changes. The same delayed case, npm run build, npm run lint and 13 workspace scenarios passed. The independent review found no issues.

## Deferred

None.

## Stand

Accepted after the mobile regression fix. On 7fe60f5 plus the correction, the new clean checkout passed setup and npm run verify again with the same suite and intentional private skips described above. The mobile-input/ manifest matched. The test still requires a single visible event and now also verifies the publication and URL. Follow the [branch runs](https://github.com/Saturas90/ReplayTheSky/actions/workflows/verify.yml?query=branch%3Acodex%2Fissue-0021) for the hosted result on the final commit. Reopen on failure.
