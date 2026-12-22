# Acceptance and evidence

These contracts include planned tests. Available commands are distinguished below. The numerical and HTTP checks performed during planning are recorded separately in the [plan](../PROJECT_PLAN.md) and [source notes](data-sources.md). A contract test uses frozen responses. A live probe never supplies a golden expectation.

## Commands

From the repository root, `npm config get strict-allow-scripts` must print `true`. Both `npm ci` and `npm ci --omit=dev` use this policy. npm fails with `ESTRICTALLOWSCRIPTS` when a dependency script lacks a decision. When updating dependencies, inspect each script and explicitly allow or deny it in `allowScripts` in `package.json`. See the [npm strict script configuration](https://docs.npmjs.com/cli/v11/using-npm/config/#strict-allow-scripts).

The demo, probe, check and local-file workspace commands below are available. Selected GCN network fetch and explicit Fink refresh are available in the local workspace. `npm run live` remains planned. Live Fink behavior is unverified and verified IRSA images require a private local package. See [UI demo](ui-demo.md#tests) for current setup and results.

Use the [selected toolchain](architecture.md). From ISSUE-0002, provision Rust 2024, rustfmt and Clippy. In `crates/replay-evidence` run `cargo fetch --locked` during setup and after dependency changes. Check with `cargo fmt --check`, `cargo clippy --locked --offline --all-targets -- -D warnings` and `cargo test --locked --offline`. Run `cargo run --locked --offline --example replay -- 2026-03-22T04:35:00Z` to inspect the refined position. Keep the TypeScript probe as the A1 reference.

From the repository root on the latest supported Node 26 LTS patch with npm:

1. Start with `npm ci` to install the locked dependencies. From ISSUE-0004 also provision Chromium during setup with `npm exec -- playwright install chromium` on a supported host with browser system dependencies. No downloads during tests or demo.
2. `npm run probe -- fixtures/a/position.json` runs the local TypeScript entry directly with Node 26. Emit a JSON search decision. Exit 0 for an evaluated input and nonzero with a field reason for invalid input. `npm test` runs Cargo and shared offline Vitest tests including browser logic, JSON and the standalone TypeScript A1 reference probe. `npm test -- tests/core` filters Vitest while still running Cargo.
3. `npm run check` chains `prettier --check .`, `eslint . --max-warnings 0`, `tsc --noEmit`, Cargo fmt and Clippy, and `npm test`, stopping on error. Configure stable ignores for generated files, caches, local data and review logs. Check owned source, tests and tool configuration without reformatting the baseline README. Use local binaries. Keep Playwright specs out of Vitest.
4. From ISSUE-0004, `npm run build` bundles the browser through esbuild. After one-time Cargo setup described in [UI demo](ui-demo.md), **`npm run demo`** serves the Rust ZTF preview at `http://127.0.0.1:4183/`. Print the URL. No other setup at run time. `npm run e2e` builds and runs Playwright against the Rust ZTF preview on isolated port 4184, with external requests denied. Use role, text and accessible state assertions.
5. `npm run verify` aliases `npm run verify:rust`, which runs `npm run check`, `npm run e2e` and Rust browser checks. Exercise clean setup, output reproducibility, offline fixtures and both viewport sizes before each milestone. At B include real temporary SQLite files and the restore drill. Keep `npm run live -- --case A` an opt-in bounded comparison after the HTTP adapters exist. Report changes for review. Never refresh fixtures automatically.
6. For B, `npm run start` builds and serves the persistent local workspace at `http://127.0.0.1:4173/`. Use **Import** to select a local GCN Circular JSON file (ISSUE-0011). Fetch selected GCN numbers with explicit local retention consent (ISSUE-0012). Open the resulting revision in **Events**. Select a current report with a qualified cone or ZTF name and use **Refresh** for a bounded Fink lookup (ISSUE-0013). Keep the demo dataset isolated.

The [Verify workflow](../.github/workflows/verify.yml) runs on Windows 2025. It provisions Node, locked npm and Rust dependencies, rustfmt, Clippy and Chromium before running `npm run verify` with npm and Cargo offline and browser downloads disabled. It runs the checks and public browser cases described above without the private Fink ZTF and IRSA image packages, so their image-dependent tests are skipped. These settings do not enforce a system-wide network blockade.

**Rust browser acceptance.** Start `npm run demo:rust:pilot` for the guided 04:34 UTC A2 case at http://127.0.0.1:4183/. For the verified local IRSA trios use `npm run demo:rust:irsa`, starting at 04:34 with synthetic delivery at 08:05 and unknown historical availability. For the labelled two-epoch image controls use `npm run demo:rust:synthetic`. `npm run demo:rust`, equivalent to `npm run demo`, opens at 08:01 UTC and can display the private package. See [UI demo](ui-demo.md) for setup. The default `npm run verify` runs Rust and browser checks using port 4184.

Add tools only when needed. A check must execute its actual suites and fail on missing inputs, test discovery failures or unexpected network use. Record command, tested revision or diff, result, relevant counts and limits. For a scientific regression, demonstrate the old observable fault and its fixed result with an independent expectation. Avoid testing implementation shape.

## Case A

**Frozen facts**, independently compared with [source probes](data-sources.md). Positions use RA and Dec in J2000 degrees. These examples guide fixture construction. Keep names and numbers out of production decisions.

| Source | Published UTC | Expected extraction |
| --- | --- | --- |
| [44068](https://gcn.nasa.gov/circulars/44068) | 2026-03-21T13:01:43.196Z | EP260321a. WXT (149.894, +0.397), 3′ and FXT (149.9260, +0.4181), 20″. Both 90% in one version and one knowledge step. |
| [44075](https://gcn.nasa.gov/circulars/44075) | 2026-03-22T04:32:32.742Z | Refined FXT (149.9287, +0.4177), about 10″ at 90%. Keep the initial centre. |
| [44084](https://gcn.nasa.gov/circulars/44084) | 2026-03-22T23:06:20.415Z | Proposed ZTF26aaonmha, March 22 g at 07:35:25, 19.7 ± 0.2 mag. Separate r limit 19.6 at 07:12:13. Rubin artefact caution applies to Rubin. |

The minimal **normalized** probe input for ISSUE-0001 is

```json
{"origin":"GCN/44075/FXT","shape":"circle","frame":"J2000","raDeg":149.9287,"decDeg":0.4177,"radius":{"value":10,"unit":"arcsec"},"confidence":0.9,"stationary":true}
```

The historical optical selection is also normalized. Both times are rounded to the nearest second. Their exact original JD strings, coordinates and uncertainties are preserved below.

```json
{
  "provider":"ZTF",
  "objectId":"ZTF26aaonmha",
  "detections":[
    {"candid":"3367316265315015017","jd":"2461121.8162615998","utc":"2026-03-22T07:35:25Z","raDeg":149.9287041,"decDeg":0.4184451,"band":"g","mag":19.699455,"sigmaMag":0.175448,"availableAt":null},
    {"candid":"3371321755315015006","jd":"2461125.8217592998","utc":"2026-03-26T07:43:20Z","raDeg":149.9286519,"decDeg":0.4184419,"band":"g","mag":17.624,"sigmaMag":0.062343374,"availableAt":null}
  ]
}
```

**Synthetic delivery variant only.** Deliver 44068 on March 21 at 13:05 UTC. On March 22 deliver 44075 at 04:35, a one-object cone response plus the first measurement at 08:00, and 44084 at 23:10. Include no summary of later detections. In a separate image-success control release a labelled synthetic raster trio at 08:05. For a two-epoch test extend only that dataset with the second measurement on March 26 at 08:00 UTC and distinct synthetic images at 08:05. Keep historical availability null. Normalized test schedules exercise replay without asserting that the historical cone had these delivery times.

| Test | Stimulus | Pass condition |
| --- | --- | --- |
| A1 | Supply only the probe input, remove every optical ID and later report | Emit a cone with origin, RA 149.9287, Dec 0.4177 and radius 10 arcsec. No object parameter. A 20″ input qualifies, 3′ becomes 180″ and is deferred with reason. Unknown unit, non-finite value or invalid Dec cannot issue work. |
| A2 | Advance through [guided replay](sky-map-and-replay.md#guided-replay) at boundaries including exactly 08:00 | Search exists before the answer. First detection is inside at **2.6824″ ± 0.01″**. Only 44084 adds explicit report support. One detection, one candidate, physical link open. A frozen cone contains exactly one object. A two-object variant evaluates both. |
| A3 | Start with 44084 alone, no cone or local history. Then test both paths together | Assert a history request for exactly `ZTF26aaonmha` before any reply. Deliver a complete answer scoped to that request. Match the March 22 detection once. Test −0.5 s inclusive and +0.5 s exclusive for exact synthetic instants. Duplicate with a new ID at identical time, band and photometry yields ambiguity and no chosen image. Zero eligible matches leaves the statement unresolved. |
| A4 | Select each point and its related report, fail individual image requests | The earlier report always references March 22. Three independently labelled kinds or per-kind reasons and links. Before 08:05 no test image. Replacing the March 22 response with March 26 bytes or an invalid PNG fails visibly. A separate control decodes and displays all three labelled test rasters. B additionally requires [a verified real trio](data-sources.md#image-binding). |
| A5 | Compare both g points on March 26 | The later point plots higher by 2.075455 mag in the reported measurements. Show uncertainties, band, sign limitations and no inferred class. A synthetic r point stays separate. |
| A6 | Replace IDs consistently, change coordinates and shuffle raw arrival order while retaining scientific clocks | Expect renamed outputs, a newly calculated separation and the same decision rules. For permutations alone expect identical canonical scientific state. Repeat through CLI, adapter and browser as they land. |

## Case B

**Frozen and checked against GCN.** All dates below use UTC. Replay both a subset and the supplemented archive. Do not mix the chronological December case into the March demo.

From `crates/replay-evidence`, run `cargo run --locked --offline --example case_b` to inspect the Rust reconstruction. It uses attributed paraphrases of the sources and separately labelled synthetic controls and receipts. Its version views and geometric comparisons are derived assessments, with no actual network request.

| Report | Publication | Specific assertion |
| --- | --- | --- |
| [46456](https://gcn.nasa.gov/circulars/46456) | Dec 16 2026 11:28:49.550 | GRB 261216B. SVOM/ECLAIRs trigger and MXT follow-up remain distinct. |
| [46457](https://gcn.nasa.gov/circulars/46457) | Dec 16 11:46:29.434 | COLIBRÍ optical candidate with its own instrument evidence. |
| [46458](https://gcn.nasa.gov/circulars/46458) | Dec 16 12:09:04.400 | SVOM/VT (303.73743°, +81.77884°). Frozen v2 edited at 13:08:16.224. |
| [46462](https://gcn.nasa.gov/circulars/46462) | Dec 16 13:58:48.358 | EP261216a and GRB 261216B paired with contextual references. Different GCN group from 46456. |
| [46479](https://gcn.nasa.gov/circulars/46479) | Dec 18 10:25:28.435 | Separate refined FXT report (303.7429°, +81.7794°), 10″ at 90%. |

- **B1.** With only v2 and independently dated publication metadata, a public 12:30 view shows missing text. Without that metadata even the gap stays hidden. Add [real v1](https://gcn.nasa.gov/circulars/46458/1) in a separate reconstruction and show v1, then v2 at its edit. Check the actual version anchor even though the bodies match.
- **B2.** Synthetic receipts on Dec 16 at 13:20 for v2, 13:25 for v1 and 13:30 for v2 again. At 13:15 the received view has neither. At 13:21 only v2 is known. At 13:31 retain both with v2 current. In a separate synthetic amendment move one position outside the earlier region after a delay. Keep the prior result at earlier cutoffs, withdraw lost support and issue new work at receipt. Reversing the amendment creates another revision.
- **B3.** After 46479 the VT and FXT separation is **3.4630″ ± 0.01″**. Show the common discussion, differing group hints, both measurements and prior 46462. No physical confirmation. A comparison-only variant cannot join discussions automatically.

## Case C

Each row is a separate negative control. A result in the last column fails the test.

| ID and input | Required observation | Failure witness |
| --- | --- | --- |
| C01 · Same date, GRB A and B, or trigger `001` vs `1` | Distinct scoped keys | Collapsed case or trigger |
| C02 · Comparison citation and repeated quotation | Reference only, one evidence origin | Physical edge or extra independent vote |
| C03 · Two candidates, one negated | Denial attached only to its subject | Both rejected or wrong subject |
| C04 · `GCNs 44068, 44075` and `GCN Circ. 44084` | All three references | Lost or invented number |
| C05 · RA 359.999° and 0.001° at Dec 0° | 7.2″ ± 0.01″ | Long path around sky |
| C06 · Radius 3′ | 180″ in the normalized record | Passed as 3″ |
| C07 · Two similar neighbours, plus A–B and B–C | Both alternatives, independent edges | Winner by order or inferred A–C |
| C08 · One star, two episodes | One source with distinct possible events | Forced event merge |
| C09 · Outside exposure, unknown band, missing primary radius | Respectively withhold attachment, band match and containment | Invented time match, band or confidence |
| C10 · 429, timeout, empty 200, measured limit | Deferred, transport failure, completed empty, censored observation | Any two treated alike |
| C11 · v2, v1, v2 | Two versions and one active v2 | Regression or double count |
| C12 · Changed payload under one version key | Keep both, flag conflict when visible | Last write wins |
| C13 · Retraction and later split or merge | Remove lost support now, preserve old links and history | Deleted evidence or silent redirect |
| C14 · Wrong detection or corrupt cutout | Reason and source, no fallback | Latest or stale image displayed |
| C15 · Permutations and duplicate receipts | Same final cases, evidence and reasons | Outcome changes with delivery order alone |
| C16 · New group, cache, alias or classification after cutoff | Identical earlier view | Changed search, labels or counts |
| C17 · Unknown frame, polygon, moving source, wide probability map | List with explicit limitations | Point estimate or automatic cone |
| C18 · Two different payloads without revision order | Preserve unresolved variants | Arbitrary current text |

**ID1.** Start with these **synthetic unquoted** raw JSON tokens. Capture expected decimal strings before any deserialization.

```json
[{"i:candid":3367316265315015017},{"i:candid":3367316265315015018}]
```

Assert two exact strings after decoding, SQLite round trip, JSON response, browser selection and respective `candid=` URL parameters. Reject pre-parsed numeric IDs, duplicate keys and fractional or exponent tokens. The negative control with ordinary JavaScript number conversion loses the distinction. Extend this same contract at each new boundary.

## Browser and map

- **UI1** runs the full [first visit](sky-map-and-replay.md#first-visit) and guided replay on 1280 × 800 and 390 × 844 with a frozen clock. At A verify actual source text, evidence, labels, reasons, selectable images or fallback, and a cold reload. At B add the map, playback and responsive panel. Test keyboard operation, touch-sized controls, readable legend, focus return and no clipping. Compare fixed screenshots if needed. No controls required before their issue.
- **MAP1** uses the [overview](sky-map-and-replay.md#overview). At 720 × 360 expect (180°, 0°) → (360, 180), refined FXT → (420.1426, 179.1646), case B VT → (112.52514, 16.44232) within 0.001 px. Inverse these fixed pixels to within 0.00001° using unrounded controls. Seam x values 0.002 and 719.998 are neighbours. Test two nearly coincident cases, competing instruments and missing coordinates. One group must expose two choices. Select a point, then a different list row, keeping UTC fixed. Use a second synthetic case at the same cutoff for that test.
- **MAP2** compares the [local field](sky-map-and-replay.md#local-field) to A and B, with north up and east left. Relative to refined FXT the first point is about 0.01476″ left and 2.68236″ up. Relative to B VT, FXT is about 2.816″ left and 2.016″ up. Check offsets to 0.01″ in coordinates and 0.5 px after rendering. Invert the centre and a known off-axis point. Double zoom and measure both radii and scale bar. Compare earlier 20″ and separate 180″ layers. Verify unchanged event count and distances.
- **UI2** seeks in both directions, plays, pauses, skips and changes filters. Test a future-only link against a nonexistent ID, Back, missing dataset, failed imagery, disabled map and absent background. Require recovery through the list. Rewind during an in-flight image request and after a warm cache. Verify the last-visit summary lists new, changed and withdrawn items only when eligible.

## Integrity and operations

**TIME1.** For every synthetic boundary compare a cold prefix with two runs that respectively replace and remove **all** future inputs. Include versions, aliases, event lineage, ranking evidence, current object metadata, detections, image bytes, cached searches and filenames. Compare requests, order, reasons, exposed API payloads, counts, selectable items, routes, DOM, tooltips, image access, viewport and axis bounds. Normalize only run IDs, execution duration and opaque dataset handles across equivalent test copies. Check actual dataset selection separately. Unknown optical availability excludes both real measurements from strict historical replay. Test leap day, midnight, JD 2451545.0 at 2000-01-01 noon in its scale, MJD 57754.0 UTC = 2017-01-01T00:00:00Z = 00:00:37 TAI, the preceding leap second and expired conversion data.

**DATA1.** Exercise the [source contracts](data-sources.md) through frozen files, mocked HTTP and the same downstream ingestion path. Supply arbitrary IDs, a multi-instrument text, unsupported format, empty body, unknown fields, wrong identity, missing page, changing pagination, denied access, uncovered region and pending processing. Check diagnostic reasons, retry caps, partial progress and resume without duplicates. Verify malicious markup stays text, unsafe URLs and redirects cannot be fetched, and path traversal, oversized content and secret-bearing diagnostics are prevented. Keep the optional live probe separate.

For ISSUE-0011 and ISSUE-0012, drive **Import** from an empty local store with a new fixture file, then a different GCN number through mocked HTTP. Select each new event, inspect the exact source passage and reload its pinned link after restart. Fail if the demo data appears instead. For ISSUE-0013, return a successful empty cone at 04:35, then refresh at 08:00 with the same position and no 44084. Require a fresh lookup and one new candidate while the earlier view stays empty. For a separate named lookup, deliver one match with a missing page. Keep attachment open. Supply a second matching detection on that page and require ambiguity.

For [ISSUE-0028](issues/ISSUE-0028/kontext.md#verification), reopen a pinned revision at an inclusive cutoff with explicitly selected lookup handles. Check each release, public capture and local receipt against its exact edition or response. A local file alone proves no public capture. A partial response can support returned rows while coverage remains incomplete. Earlier cutoffs must exclude later receipts, even for identical text.

For [ISSUE-0029](issues/ISSUE-0029/kontext.md#verification), interrupt before page one or two. Reopen offline. Check the missing page, last usable receipt and original pin after a retry.

The local assessment implementation reads a pinned report revision and an optional selected saved lookup. Its bounded interpretation preserves alternatives, conflicting evidence and decision history when supported by those inputs. It does not infer physical identity or historical Fink availability. Withdrawal recognition requires explicit wording with a named object, report and version.

For ISSUE-0017, the recorded targeted Rust run `cargo test --locked --offline --test assessment --test fink_sync` passed 36 tests. The offline workspace browser run `node scripts/rust-ui.mjs workspace-tests` passed at 1280 × 800 and 390 × 844 using temporary databases and scripted responses. Its controls include selecting an earlier saved detection, assessing a lookup, opening earlier decisions, following evidence and returning with Back. These results apply to the recorded changes and fixtures. See the [verification record](issues/ISSUE-0017/kontext.md#verification).

**DB1.** Run the [recovery drill](architecture.md#adr-006--operations-and-recovery) with real SQLite. Interrupt after capture, after file publication, during extraction, before revision switch and mid-migration. Reopen, resume twice and verify a single complete visible revision, retained earlier views and no dangling references presented as available. Test changed migration checksum, missing blob and restoration into a new directory. Compare source anchors, evidence, file digests and repeat import.

**PROP1.** Generate coordinate pairs, poles, antipodes, near coincidences and radius boundaries. Check symmetry, 0 to 180° range and independent fixtures A, B and C05. Generate duplicate and shuffled inputs with fixed scientific timestamps. Compare normalized outcomes. Record seeds for failures. The planning control values used haversine independently of the proposed vector algorithm.

**Working performance targets.** Record machine, dataset and cold or warm conditions. At [ADR-006](architecture.md#adr-006--operations-and-recovery) scale target a first readable local case within 3 s of navigation and p95 below 500 ms over 50 warm cutoff changes excluding network. A miss triggers profiling, with correctness required throughout. These engineering goals were measured on a synthetic local dataset. The debug run reached 937 ms for the first view and 1032 ms p95 for cutoff changes, missing the warm target. The release run reached 334 ms and 298 ms respectively. See the [verification record](issues/ISSUE-0023/verification.md) for conditions and limits.

## Evaluation after B

Use A and B for development only. Before testing, freeze rules, K, search horizon, corpus, source coverage, matching unit and UTC observation window. Split by entire astrophysical episode including aliases, related reports and reused source histories. Hold out independent events and covered negatives. Record reference provenance, first explicit matching claim, corrections, disagreement and adjudication confidence. Keep unknown labels separate. Evaluate only strict documented availability. Count each event–candidate pair once at first proposal. Freeze display order and report ties at the K boundary separately.

| Metric | Numerator or statistic | Denominator and exclusions |
| --- | --- | --- |
| Hit@K | Labelled positive cases with a correct proposal among the first K at the fixed cutoff | All eligible positive cases, including no proposal |
| Precision | Independently supported proposed pairs | All adjudicated proposed pairs, report unlabelled count separately |
| False alarms | Distinct adjudicated false proposals | Covered UTC days, excluding documented outages and unassessed windows |
| Open share | Cases unresolved, disputed or lacking a unique outcome at cutoff | All eligible cases, break down missing data separately |
| Lead | First explicit public mention of the same association minus first reproducible eligible proposal, report median, distribution and positive count | Matched cases with both bounds and adequate prior coverage. Report excluded and censored cases, including missed proposals. |

Compare against the earliest documented qualifying mention across the declared sources, including other aliases. [44081](https://gcn.nasa.gov/circulars/44081) and [44082](https://gcn.nasa.gov/circulars/44082) already discuss an optical explanation before 44084. Investigate identity before choosing a baseline. Naming a particular ZTF observation and proposing an optical association are different endpoints. Neither the synthetic schedule nor two selected demonstrations measure discovery performance or when researchers first knew.

See the [offline availability and lead protocol](issues/ISSUE-0027/protocol.md) for reproduction and controls.
