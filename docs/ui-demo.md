# Local UI demo

This cross-issue prototype responds to a later UI request and does not complete the planned issues. It starts paused at 08:01 UTC on 22 March 2026. The first report is at 13:02 on 21 March, the first optical signal and images at 08:00 on 22 March, and the second observation at 08:00 on 26 March. Deliveries are simulated and do not establish a discovery. The centered 90° gnomonic view is a demonstration, not a full-sky map. There is no live API or CLI.

## Run locally

On 18 December 2026 this was verified with Node 26. Stop any running development server before installing on Windows to avoid an esbuild file lock.

```powershell
npm ci --no-fund --no-audit
npm exec -- playwright install chromium --only-shell # optional browser provisioning
$env:REPLAY_DIR = '.local/demo'
npm run demo
```

Open http://127.0.0.1:4173/ on the same machine. The server binds to loopback. Stop it with Ctrl+C. Set `REPLAY_DIR` to the separate local demo data directory, or use `fixtures/ui` for the image-free fixture. The directory contains `replay.json`, optional `sample-markers.json` and a relative `cutouts/` directory. Data is read at startup. The locally ignored `.local/demo/` package used in verification contained six original ZTF PNGs via Fink. Keep local data and private paths out of published material.

## Explore

Drag the map, zoom or recenter it, and use Layers to toggle the illustrative sky, coordinate grid and markers. The stars and dust are illustrative and can be switched off. Sample markers are fictional and carry no observational evidence. Select an event for its details, light curve, source links and position comparison. Select a photometry point to inspect its Template, Science and Difference images. Use the timeline to play, pause, change speed, step or jump to milestones and times. Rewinding changes which evidence is visible.

For a short route, press Left twice on the focused timeline slider, select Play, use the date control to jump to 26 March, open Evidence, then choose Settings > Reset demo.

The image package binds bytes to an exposure using filenames, source URLs and SHA-256 checks. This is not an independent WCS or sky-registration verification. External source pages may contain later revisions. The position comparison is geometric.

## Implementation and evidence

The local prototype uses `src/core/view.ts` for view types, `src/core/snapshot.ts` for time-filtered snapshots, `src/adapters/demo.ts` for package loading and image checks, and `src/app/http.ts` for the local server. A later source can integrate by supplying the replay contract used by the snapshot layer.

`npm run verify` passed 13 Vitest tests and 11 Chromium tests. With `REPLAY_DIR=fixtures/ui`, `npm run e2e` passed 10 tests and intentionally skipped 1 image-dependent test. Local evidence is in `.gate-logs/ui-demo/verify-final.log`, `fallback-final.log` and `screens-final.log`. Screenshots were checked locally at 1672×941 (map 1199×698), 1440×900, 1280×720, 820×1180, 390×844 and 360×800. The actual 07:59 and 08:01 views were compared. Screenshots stay local. The timeline places 08:01 at 80.056% of the 30-hour window. The inset shows projected positions and the 10″ radius separately from the original images because their pixel registration is unverified.
