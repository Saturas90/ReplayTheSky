# Local UI demo

The default demo uses the Rust replay service. The [project register](../PROJECT_PLAN.md#task-register) tracks acceptance. It starts paused at 08:01 UTC on 22 March 2026. The first report is at 13:02 on 21 March, the first optical signal and images at 08:00 on 22 March, and the second observation at 08:00 on 26 March. Deliveries are simulated and do not establish a discovery. The centered 90° gnomonic view is a demonstration, not a full-sky map. There is no live API. The separate `npm run probe` command is available.

## Run locally

With Node 26 and a Rust 2024 toolchain with Cargo, provision dependencies from the repository root. Stop any running development server before installing on Windows to avoid an esbuild file lock.

```powershell
npm ci
cargo fetch --locked --manifest-path crates/replay-evidence/Cargo.toml
npm run demo
```

Open http://127.0.0.1:4183/ on the same machine. `npm run demo:rust` is an alias for the Rust-backed default. The launcher `scripts/rust-ui.mjs` also detects a local toolchain when `cargo` is absent from PATH. Stop with Ctrl+C.

## Local Circular workspace

After the setup above, run `npm run start` and open http://127.0.0.1:4173/ on the same machine. Choose **Import** and select a local GCN Circular JSON file. Open the resulting revision in **Events**, then inspect its evidence and source passage. Bookmark the revision link. To return to the same view after stopping the server with Ctrl+C, run `npm run start` again and open the bookmark. The persistent workspace is separate from the demo on port 4183.

In **Events**, search names or aliases and filter by UTC interval, instrument and status. Select a result or an eligible map symbol to open the same event. Counts and off-map reasons remain available in the list, including when the map is hidden. Filters apply after assessment and do not change it. Saved links and browser Back restore deliberate views.

On the latest report view, expand **Since last visit** to compare new, changed and withdrawn report events with the locally acknowledged revision. This comparison covers all report events regardless of display filters. Choose **Acknowledge this revision** to record the visit explicitly. Opening an event alone does not acknowledge it. Historical and separately scoped reads do not expose later visit state. Saved Fink lookups retain their own scope and do not silently enter the report-only comparison. Bookmark a report or saved lookup view to reopen its pinned evidence.

In a workspace report view, expand the cutoff control to select **Strict received**, **Strict public** or **Archive reconstruction** and a UTC report cutoff. The cutoff is inclusive. Received time uses local receipts. Strict public uses independently dated GCN releases and verified public captures, excluding local file uploads and undated releases without a capture. A creation date does not establish when an edit became public. Archive reconstruction infers dates from report metadata and excludes undated editions. Present-day selection bias and gaps limit its conclusions and it does not score a lead. Unknown availability cannot authorize a strict view.

Earlier GCN fetches without an integrity-verified binding to the fetch mode do not prove a public release. A new plausible live fetch can provide evidence on a new pinned revision, but does not change an earlier pin. A known unresolved membership gap makes the public and archive views unavailable. Keep synthetic test directories separate from real workspaces. Older unmarked synthetic file imports cannot be reliably identified after the fact.

The pinned revision supplies the report membership. The event index and assessment are rebuilt from eligible reports before filters are applied. A saved Fink lookup has its own cutoff and an optional time for its latest usable response, shown separately from the report cutoff. Its unconfirmed live time scale does not establish historical availability. Changing the clock can change which pinned evidence is visible. Links preserve the chosen clock and cutoff, and current external archive links may include later edits. Visit comparisons remain limited to the latest report overview and do not expose later visits in historical or scoped views.

The workspace displays current and earlier versions supported by the imported evidence, linked discussion evidence and position comparisons as derived assessments. Extraction uses a bounded grammar and can leave unsupported or ambiguous statements unresolved. A local receipt supports received-time replay. Historical availability and physical identity require separate evidence. Run `npm run build` and then `node scripts/rust-ui.mjs workspace-tests` for the offline browser check. It exercises an empty temporary store, source passages and a saved link after restart. See the [ISSUE-0011 evidence](issues/ISSUE-0011/kontext.md#persistent-workspace) for the recorded checks and limits.

To fetch reports, open **GCN**, enter comma-separated decimal IDs in **Circular numbers**, check the consent box for local retention and choose **Fetch numbers**. The request contacts the fixed GCN host and saves permitted responses and receipts in the local workspace. Choose **Check archive** for a bounded recent window. Review new receipts, repeats, rejections, failures and conflicts. The request history counts reports pending publication at receipt. A later repair in the same action may have published them. Check the current pending count, gaps and age of the last complete window separately. A new receipt does not necessarily mean a new file. Choose **Resume** to continue incomplete work after a pause or restart. Opening a saved revision does not fetch again. The check covers two pages with five entries each. Choose **Resume** when prompted to confirm the same window on a second pass. Coverage remains limited to those pages.

Offline workspace tests use synthetic responses and exercise number selection, partial results, restart, archive confirmation and saved links at desktop and mobile sizes. They do not establish live service behavior. See the [ISSUE-0012 record](issues/ISSUE-0012/kontext.md#workspace) for the checks on that state.

Select a current report with a qualified search cone or ZTF name and check the consent box before choosing **Refresh**. This explicitly sends the lookup to Fink and stores the result locally. Use **Retry** to resume incomplete work and **Open last saved** to restore a previous result. The view warns when results may be stale. Object and detection identifiers are shown exactly. Restarting the workspace restores saved results without fetching.

The Fink view is limited to the available response. Coverage and the live time scale are unconfirmed, so it cannot establish historical availability. The HTTPS transport uses a fixed Fink destination and public IPv4. Offline tests use synthetic responses. Live service behavior remains unverified.

To inspect an older saved lookup deliberately, open the saved results for the relevant report and follow **Earlier evidence** on a detection when offered. The link opens that saved lookup and its identified detection. Choose **Assess this lookup**, open the event and select a candidate to inspect its decision evidence. Expand **Earlier decisions** to revisit an earlier decision. **Assess with latest reports** combines the selected lookup with the latest reports. Browser Back returns to the preceding view. These actions read saved data and do not request a refresh.

Assessments retain supporting and opposing evidence, alternatives and reasons for changes where the stored inputs support them. Source and detection links lead back to their evidence. Recognition is deliberately narrow. For example, an explicit withdrawal must match the supported wording and identify the object, Circular and version. Other wording can remain unresolved. Geometric agreement and report claims do not establish physical identity.

For the separate offline Case B reconstruction, run `cargo run --locked --offline --example case_b` from `crates/replay-evidence`. It uses attributed source paraphrases and separately labelled synthetic controls and receipts. It makes no actual network request.

For offline workspace backup and restore, see [Recovery](recovery.md).

## Optional data

Set `REPLAY_DIR` to the separate local demo data directory, or use `fixtures/ui` for the image-free fixture. The directory contains `replay.json`, optional `sample-markers.json` and a relative `cutouts/` directory. Data is read at startup. The locally ignored `.local/demo/` package used in verification contained six original ZTF PNGs via Fink. Keep local data and private paths out of published material.

The preview shows two 63×63 ZTF image trios via Fink at 08:00 UTC on 22 and 26 March. If the package is missing or an image does not match, the slot explains the absence without pixels. There is no automatic synthetic replacement.

## Replay mode

In the Case A demo, open **Replay mode** to choose a clock policy. **Synthetic delivery** is the default and uses the simulated schedule described below. **Strict public** shows independently dated publication notices only. The exact report versions and measurement release times are unknown. **Strict received** has no verified local captures of these reports or measurements in the March period. Neither strict view establishes March availability of the report content, measurements or images.

**Archive reconstruction** places the selected paraphrases at publication dates and measurements at exposure times under an explicit UTC assumption. Present-day selection bias and gaps limit this inference. It cannot establish discovery priority. Images without a proven availability bound remain unavailable. Current external report pages can include later edits. Publication notices do not prove that the current text was available then.

The knowledge cutoff is inclusive. Observation chronology limits exposures within that fixed knowledge snapshot. Exact fractional times are retained in links and displayed when needed. Links and browser Back preserve mode and time. Links pinned to an earlier revision of the replay rules open the dataset chooser. These controls describe the frozen Case A demo. The workspace has separate report clock controls described above.

## Control modes

The normal preview starts and resets at 08:01 on 22 March with the first image trio when available. The initial visible 30-hour window runs from 08:00 on 21 March to 14:00 on 22 March UTC. Five milestones run from the 13:02 alert on 21 March to 08:00 on 26 March. Left and Right on the focused timeline move one minute. **Previous change** and **Next change** jump between milestones. `npm run demo:rust:synthetic` and `npm run demo:rust:pilot` start at 04:34 with the first alert at 13:05. Synthetic test images begin at 08:05. The pilot has no pixels. Both use the same port. Stop with Ctrl+C. `npm run verify` runs the Rust checks on a separate loopback server at port 4184. The Rust server and CLI share point-1 geometry. The TypeScript probe remains available for A1. These controls do not establish historical or live availability.

Rust uses fixed Case A evidence and reads optional synthetic `sample-markers.json` and bound images from the package. This is not a general import. Without a package it uses embedded sample markers and no images. A valid manifest without valid markers leaves the sample layer absent. The Rust service supplies map IDs, directions and circle vectors. Images are embedded PNGs. Rust retains its own explanations and measurement precision.

## Tests

For browser checks install Chromium with `npm exec -- playwright install chromium --only-shell`. Full Rust verification also requires rustfmt and Clippy.

| Command | Purpose |
| --- | --- |
| `npm test` | Rust and shared Vitest tests including the independent A1 probe |
| `npm run test:rust` | Rust tests alone |
| `npm run check` | Lint, type checks and tests |
| `npm run e2e` | Shared browser tests on port 4184 |
| `npm run verify` | Full checks including Rust browser tests |

`npm test -- tests/core/position.test.ts` filters Vitest to the position tests while still running Cargo. The [integrated verification record](issues/ISSUE-0009/kontext.md#stand) describes the tested state at that time.

Data, snapshot and HTTP behavior is tested in Rust. `crates/replay-evidence/tests/core.rs` checks timed evidence and source boundaries. `crates/replay-evidence/tests/correlation.rs` checks candidate evaluation and geometry. `crates/replay-evidence/tests/browser.rs` checks replay views, image timing and request validation. `crates/replay-evidence/tests/browser.mjs` exercises the browser service. `crates/replay-evidence/src/adapters/case_a/ztf/tests.rs` checks optional markers and image binding. Shared TypeScript tests cover UI logic and the independent position probe.

Earlier results apply to their recorded source states and do not establish a result for the current changes. These checks do not independently qualify FITS or WCS registration.

## Explore

Drag the map, zoom or recenter it, and use Layers to toggle the illustrative sky, coordinate grid and markers. The stars and dust are illustrative and can be switched off. Sample markers are fictional and carry no observational evidence. Select an event for its details, light curve, source links and position comparison. Select a photometry point to inspect its Reference, Science and Difference images. Use the timeline to play, pause, change speed, step or jump to milestones and times. Rewinding changes which evidence is visible. Search event names and eligible aliases or filter by UTC opening interval, instrument and status. The list and map share these filters. Select an event from either, including off-map events in the list. Deliberate filters and selections are preserved in links and browser Back. Demo favourites are separate from workspace visits.

In the Rust demo on port 4183, press Tab until the timeline slider is focused at 08:01, then press Left twice to reach 07:59, before the candidate. Select Next change to reach 08:00 and open Evidence for one point. Press Escape, select Next change to reach the 23:10 GCN 44084 report, then select it again to reach 26 March 08:00. Open Evidence again for two points. Press Escape, then choose Settings > Reset demo.

The image package binds bytes to an exposure using filenames, source URLs and SHA-256 checks. This is not an independent WCS or sky-registration verification. External source pages may contain later revisions. The position comparison is geometric.

## Implementation and evidence

The Rust service starts through `scripts/rust-ui.mjs` and supplies fixed Case A evidence to the shared TypeScript UI. `fixtures/ui/replay.json` is a minimal image-free Rust manifest. The fixture also provides map markers. Images are delivered inline.

The explicit local `npm run demo:rust:irsa` mode starts at 04:34 UTC and reads the two qualified IRSA archives described in the [qualification guide](issues/ISSUE-0014/qualification.md). It displays both verified trios on the separately labelled synthetic delivery schedule, starting at 08:05. Historical availability is unknown. The cache and revision identifier are scoped to one server process. Keep both archives and previews private. Use **Next change** to reach the 08:00 measurement on each day and again for the 08:05 packet check. In **Evidence**, open a cutout and expand its provenance. A missing or corrupt packet leaves its slots unverified. Restarting the server invalidates the old links. The separate Fink package cannot supply replacement pixels.
