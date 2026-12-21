# ReplayTheSky

## Decision brief

Open the offline demo on EP260321a. Select the second X-ray report and watch the FXT radius fall from 20″ to about 10″ around a **different centre**. Step forward to a g-band detection, open its evidence and see why a separation of 2.68″ makes it a candidate. Step back to see exactly what disappears. Delivery times in this demonstration are synthetic.

**Goal.** Explore how independent observations change a case over time. Could software have connected astronomical observations before scientists published the connection? The README describes correlation and replay. Testing for a lead adds a hypothesis. Even an earlier reproducible suggestion would tell us nothing about private recognition.

**Decision.** From ISSUE-0002 use Rust for ingestion, scientific calculations, replay and the local service. Keep strict TypeScript for browser interaction and the accepted [ISSUE-0001](docs/issues/ISSUE-0001.md) reference probe. The largest uncertainty is whether the optical data were actually retrievable early enough. Revisit distribution rights before bundling third-party material.

## Starting point and route

At inspection on 2026-12-18, `main` at `d0476a0` contained only the original README. The browser proof was to precede its expansion. Local tool observations were not version pins.

Start with the [task register](#task-register) and the selected issue. [Architecture](docs/architecture.md) records stack, boundaries, storage and recovery. [Source contracts](docs/data-sources.md) distinguish observed responses from assumptions. [Correlation](docs/event-correlation.md) owns eligibility and inference. [Sky map and replay](docs/sky-map-and-replay.md) describes the screens. [Acceptance](docs/acceptance.md) owns fixtures, commands, controls and evaluation. [Agent instructions](AGENTS.md) govern future sessions.

Work backwards from the click. An explanation needs a specific detection, a reported position and traceable evidence. Those need an exact reader and a time-filtered set of facts. A position alone can trigger a search. First demonstrate that query offline, then add timed delivery, attachment, the browser and image states. The same snapshot later feeds a map and playback.

## Commitments

P0 denotes the core experience or a correctness gate. P1 is also required for the MVP. P2 is conditional scope after B. The following product requirements come from the project brief. Design choices and sizes below are working assumptions.

| ID | Priority and user value | Implementation by issue number | Automated evidence |
| --- | --- | --- | --- |
| R1 | P0 · Open an offline case and inspect sources | 0001–0005 | [A1–A6](docs/acceptance.md#case-a), [UI1](docs/acceptance.md#browser-and-map) |
| R2 | P0 · Discover candidates independently and understand alternatives, exact claims and withdrawals | 0001–0003, 0011, 0013, 0016–0017 | [B1–B3](docs/acceptance.md#case-b), [C01–C18 and ID1](docs/acceptance.md#case-c) |
| R3 | P0 · Rewind without later information, compare measurement and knowledge time | 0002–0004, 0009, 0010, 0019 | [TIME1 and PROP1](docs/acceptance.md#integrity-and-operations), UI2 |
| R4 | P0 · Browse events, follow a stable link, explore the sky at two scales on desktop and phone | 0007–0009, 0018, 0022 | [UI1–UI2, MAP1–MAP2](docs/acceptance.md#browser-and-map) |
| R5 | P1 · Inspect a light curve and the right images with provenance | 0005, 0013–0015 | [A3–A5](docs/acceptance.md#case-a), C14, ID1 |
| R6 | P1 · Import selected files or reports, see changes and recover after interruption | 0010–0013, 0016–0020 | [DATA1 and DB1](docs/acceptance.md#integrity-and-operations), C10–C13, UI2 |
| R7 | P1 · Reproduce an AI-built result from the public entry point | 0006, 0021–0023 | [Clean setup and verification](docs/acceptance.md#commands), offline first visit, documented evidence |

## Delivery

**A · A working event file.** With dependencies and Chromium installed, run `npm run demo` offline on a frozen, attributed EP260321a selection. Choose the initial and refined reports, advance to the candidate and inspect the source, g photometry and three image slots. ISSUE-0004 is the first browser slice. ISSUE-0005 closes A with observation-specific media or reasons, the light curve and the offline browser checks for R1. Unproven early availability and image reuse stay visible. A has no live import, database, continuous playback or dependency on a map. The README task becomes eligible at this point and follows the prioritization below.

**B · Usable observatory.** Extend the same app to both cases, adversarial inputs and user-selected files and IDs. ISSUE-0007 synchronizes map, case and list. ISSUE-0008 resolves arcseconds. ISSUE-0009 adds controlled playback. Switch times and instruments, inspect real images and revisit a changed or withdrawn assessment using a pinned link. Use the [local workspace](docs/acceptance.md#commands) to import reports and open saved revisions. A local database preserves versions. Exit at ISSUE-0023 after R1–R7, including verified image binding, recovery and replay isolation. External coverage and availability can remain unknown for a given observation. No dependency on a stream, model, paid service or public host.

**C · Evidence-led extensions.** Choose one experiment at a time after B. Each must improve a measurable question on the [held-out evaluation](docs/acceptance.md#evaluation-after-b) or demonstrate a requested new view. Account for data access and operating cost before promotion.

| Order | Input and action | Observable result and graduation test |
| --- | --- | --- |
| C1 | Replay recorded Circulars and WXT Notices, then compare optional live capture with archive polling | Show latency and gaps separately. Adopt only if earlier evidence survives the same no-leak tests and disconnect recovery. Add notifications only after measuring false alarms. |
| C2 | Sample a larger archive and [Rubin or historical cutouts](docs/data-sources.md#optional-adapters) | Test one additional detection and labelled context against exact time, coverage, rights and astrometry. Measure whether added observations resolve cases. |
| C3 | Compare rule extraction to classifications or optional model extraction on held-out text | Demand measurable recall improvement at a fixed false-link budget. Require cited spans, constrained schema and units, unknown output, prompt/model versions, cache, cost cap and a model-free path. Text is inert. No model can authorize actions or confirm an association. |
| C4 | Select a location or rotate the sky, then separately try a sourced distance sample | Validate an independent horizon direction or an interpretable host separation with uncertainty before adding a view. Keep the 2D chart complete without distances. |

Gravitational-wave probability maps, neutrino regions, moving targets and wide localizations need their own error models and controls before matching. Defer accounts, billing, extensive permissions, telescope control, bulk survey mirrors and a self-managed Kafka cluster until a distinct need emerges.

## Task register

This table is the only issue status authority. Numeric dependencies refer to `ISSUE-` plus four digits. S means one bounded rule or documentation change. M joins a few behaviours at one interface. Split further before starting if one session could not demonstrate the listed outcome. Each linked issue or acceptance section supplies the working contract. Every planned path and command is prospective.

| ID | Outcome and specification | Status | Priority | Size | Needs | Stage |
| --- | --- | --- | --- | --- | --- | --- |
| [ISSUE-0001](docs/issues/ISSUE-0001.md) | Offline FXT query, units and spherical controls | DONE | P0 | M | — | A |
| [ISSUE-0002](docs/issues/ISSUE-0002.md) | Decode frozen reports and raw IDs into timed evidence | DONE | P0 | M | 0001 | A |
| [ISSUE-0003](docs/issues/ISSUE-0003.md) | Evaluate cone and mention paths with reasons | DONE | P0 | M | 0002 | A |
| [ISSUE-0004](docs/issues/ISSUE-0004.md) | Open and step through the source-backed browser case | DONE | P0 | M | 0003 | A |
| [ISSUE-0005](docs/issues/ISSUE-0005.md) | Select photometry and see bound image states | DONE | P0 | M | 0004 | A |
| [ISSUE-0006](docs/issues/ISSUE-0006.md) | Publishable quick start and real case walkthrough in the existing README | DONE | P1 | S | 0005 | B |
| [ISSUE-0007](docs/issues/ISSUE-0007.md) | Select the same timed event from overview or list | DONE | P0 | M | 0005 | B |
| ISSUE-0008 | [Local field and instrument layers](docs/sky-map-and-replay.md#local-field), MAP2 | DONE | P0 | M | 0007 | B |
| ISSUE-0009 | [Playback, pause, skip, observation cursor and Back](docs/sky-map-and-replay.md#one-view-at-a-time), UI2 | DONE | P0 | M | 0008 | B |
| ISSUE-0010 | [SQLite capture, migrations and revision publishing](docs/architecture.md#adr-005--publish-only-complete-revisions), DB1 crash paths | DONE | P0 | M | 0005 | B |
| ISSUE-0011 | [Open imported files as persistent cases with extracted claims](docs/data-sources.md#bounded-extraction), C01–C04, DATA1 | DONE | P0 | M | 0010 | B |
| ISSUE-0012 | [Fetch chosen GCN numbers and bounded archive windows](docs/data-sources.md#discovery-and-resumption), DATA1 | DONE | P1 | M | 0011 | B |
| ISSUE-0013 | [Execute and refresh both Fink lookups with exact histories](docs/data-sources.md#fink-science-portal-and-ztf), ID1, C10 | DONE | P1 | M | 0011 | B |
| ISSUE-0014 | [Qualify one permitted cutout trio](docs/data-sources.md#image-binding), [packet evidence](docs/issues/ISSUE-0014/qualification.md) | DONE | P1 | S | 0005 | B |
| ISSUE-0015 | [Load, verify, cache and display real image bytes](docs/data-sources.md#image-binding), A4, C14 | DONE | P1 | M | 0013, 0014 | B |
| ISSUE-0016 | [Reconcile multiple instruments and out-of-order versions](docs/acceptance.md#case-b), B1–B3 | DONE | P0 | M | 0011 | B |
| ISSUE-0017 | [Reassess alternatives, conflict, withdrawal, split and merge](docs/event-correlation.md#deterministic-evaluation), C07–C18 | DONE | P0 | M | 0013, 0016 | B |
| ISSUE-0018 | [Search and filter events, review changes since last visit](docs/sky-map-and-replay.md#one-view-at-a-time), UI2 | DONE | P1 | M | 0009, 0017 | B |
| ISSUE-0019 | [Public, local and archive clocks across all views](docs/event-correlation.md#what-was-knowable), TIME1 with pinned conversions | DONE | P0 | M | 0012, 0015, 0018 | B |
| ISSUE-0020 | [Restore to a clean store and verify import health](docs/architecture.md#adr-006--operations-and-recovery), DB1 | DONE | P1 | M | 0019 | B |
| ISSUE-0021 | [Run offline checks and Chromium from a clean CI checkout](docs/acceptance.md#commands) | DONE | P1 | S | 0005 | B |
| ISSUE-0022 | [Extend the README with the tested map-to-source path](docs/sky-map-and-replay.md#guided-replay), actual credited screenshot and optional recording | DONE | P1 | S | 0006, 0019 | B |
| ISSUE-0023 | [Verify the complete release on clean data](docs/acceptance.md), retain evidence and unresolved limitations | DONE | P1 | S | 0020, 0021, 0022 | B |
| [ISSUE-0024](docs/issues/ISSUE-0024.md) | Rust maintenance · Remove avoidable clones and make failure handling explicit | DONE | — | M | 0005, 0011 | — |
| ISSUE-0025 | [Audit Rust ownership and failure handling across the repository](docs/issues/ISSUE-0025/kontext.md) | DONE | P1 | M | 0019, 0024 | B |
| ISSUE-0026 | [Remove unnecessary Rust copies and explicit unwrap calls](docs/issues/ISSUE-0026/kontext.md) | DONE | P1 | M | 0025 | — |

A task moves from BACKLOG to READY only when every prerequisite has evidence and required inputs are available. Claim it as IN_PROGRESS, submit it for REVIEW after checks and mark DONE only on acceptance. Return review failures to IN_PROGRESS. Record concrete impediments as BLOCKED, then reassess readiness when resolved. Reopen on invalidated evidence. Never recycle IDs.

### Sequence and ownership

Start at 0001 and follow the A chain through 0005. For one session at a time, take the highest priority ready task. Give the map branch 0007–0009 first preference among equal choices, then prefer the longer unfinished chain to the release. Use the lowest ID for remaining ties. The integration path through 0010 → 0011 → 0016 and 0013 → 0017 joins the map in 0018. Real images via 0014–0015 and archive sync via 0012 must converge at 0019 before recovery and release. Run the cheap image qualification early if that uncertainty becomes the release constraint. The register in numeric order is also a valid serial dependency order.

With explicit authorization, 0007 (`src/web`) and 0010 (repository adapter) could progress separately against the frozen snapshot contract. After 0011, GCN and Fink adapters have different source files. Serialize edits to shared schemas, fixtures, application wiring, lockfile, browser harness, register and README. Integrate and rerun boundary tests before advancing dependants.

## Decisions at risk

| Assumption | Cheapest decisive check | Decision if it fails |
| --- | --- | --- |
| A position could find the optical candidate early | Remove the later mention and every optical seed, replay only independently timed records | Require a query and no hidden inputs. Without a dated response report an open search and no measured lead. Start prospective capture in C. |
| A real image belongs to the selected exposure | Compare two detections, default latest and an independent keyed packet | Accept only a proven trio. Use a permitted direct packet if necessary. Keep B open on unresolved identity or rights. |
| Short text rules generalize | Swap subjects, move a negation and insert a comparison into frozen examples | Any false attachment narrows extraction to unambiguous spans. Expose the remainder. |
| Single process and simple SVG suffice | Measure at the [target scale](docs/acceptance.md#integrity-and-operations) | Profile missed budgets. Index, cap or change rendering before introducing another service. |
| A public example can stay small and reproducible | Clean offline install test after dependency provisioning and a rights inventory | Ship attributed factual selections and synthetic controls, keep restricted artifacts local. A code licence such as MIT is a separate owner decision. |

## Progress and next session

[Rust quick start](README.md#quick-start) and [tests](docs/ui-demo.md#tests).

[Clocks](docs/issues/ISSUE-0019/kontext.md#stand), [Rust audit](docs/issues/ISSUE-0025/kontext.md#stand), [recovery](docs/issues/ISSUE-0020/kontext.md#stand) and [guide](docs/issues/ISSUE-0022/kontext.md#stand) passed. [B verification and limits](docs/issues/ISSUE-0023/verification.md) complete. [ISSUE-0026 Rust maintenance](docs/issues/ISSUE-0026/kontext.md) received technical acceptance. Next, scope one conditional C experiment.

On 2026-12-19 the Rust preview gained local ZTF image trios and the shared UI with rewind and focus corrections. See [UI demo](docs/ui-demo.md) for checks and limits.

On 2026-12-18 a cross-issue local UI prototype passed its verification and image-free browser checks, with one intentional image-dependent skip. This historical result does not change issue acceptance or the register.

On 2026-12-19, work started on the approved [ISSUE-0001 implementation plan](docs/issues/ISSUE-0001/implementation-plan.md). The isolated TypeScript baseline at `384579f` passed `npm ci` and `npm run check` with 13 tests. This baseline predates the probe.

On 2026-12-19, all five units of ISSUE-0001 passed independent review and the project checks. On the final CLI change against `b1f422a`, `npm ci` succeeded and `npm run probe -- fixtures/a/position.json` returned the four A1 fields for GCN/44075/FXT at (149.9287°, 0.4177°) with a 10″ radius. Both `npm test -- tests/core` and `npm run check` passed all 64 tests. The [implementation record](docs/issues/ISSUE-0001/implementation-plan.md#implementation-record) includes failures, corrections and limits. Human acceptance of `c5ea619` was recorded on 2026-12-19. See the [closure summary](docs/issues/ISSUE-0001/summary.md). This made ISSUE-0002 eligible for implementation.

**Delivery A · Technical acceptance, 2026-12-19.** Verified locally on ea6debf plus the Rust integration. See [checks and limits](docs/ui-demo.md#tests).

- [0002](docs/issues/ISSUE-0002/kontext.md#stand) preserves exact IDs and reveals the 10″ refinement at 04:35 UTC.
- [0003](docs/issues/ISSUE-0003/kontext.md#stand) finds a candidate at 2.6824″. Report support leaves physical identity open.
- [0004](docs/issues/ISSUE-0004/kontext.md#stand) opens at 04:34 with `npm run demo:rust:pilot`. Both layouts passed rewind and reload.
- [0005](docs/issues/ISSUE-0005/kontext.md#stand) shows a 2.075455 mag difference and exposure-specific image states.

**Delivery B · [Map and replay](docs/sky-map-and-replay.md#using-the-frozen-demo).**

- [0007](docs/issues/ISSUE-0007/kontext.md#stand) synchronizes the Rust snapshot, map and list.
- [0008](docs/issues/ISSUE-0008/kontext.md#stand) adds local fields, circles and angular scales.
- [0009](docs/issues/ISSUE-0009/kontext.md#stand) separates clocks and restores views on Back.
- [0010](docs/issues/ISSUE-0010/kontext.md#stand) publishes verified SQLite revisions and resumes interrupted work.
- [0011](docs/issues/ISSUE-0011/kontext.md#stand) opens pinned Circulars and passages.
- [0016](docs/issues/ISSUE-0016/kontext.md#stand) reconciles versions and positions.
- [0013](docs/issues/ISSUE-0013/kontext.md#stand) adds explicit Fink refresh and exact ZTF histories.
- [0017](docs/issues/ISSUE-0017/kontext.md#stand) tracks alternatives, withdrawals and event history.
- [0012](docs/issues/ISSUE-0012/kontext.md#stand) imports GCN numbers and archive windows.
- [0018](docs/issues/ISSUE-0018/kontext.md#stand) adds event filters and local visit changes.
- [0021](docs/issues/ISSUE-0021/kontext.md#stand) verifies clean CI on Windows.
- [0014](docs/issues/ISSUE-0014/kontext.md#stand) verifies both IRSA trios.
- [0015](docs/issues/ISSUE-0015/kontext.md#stand) displays the six private cutouts with provenance and synthetic delivery in `npm run demo:rust:irsa`.

### Implementation prompt

> Read AGENTS.md and PROJECT_PLAN.md in the current ReplayTheSky checkout. Implement the next eligible issue in register priority order. Follow its contracts, run its checks and counterexamples, review the result and update the register and evidence. Leave unrelated work intact. Do not publish.

### Review prompt

> Read AGENTS.md and PROJECT_PLAN.md in the current ReplayTheSky checkout. Independently review the most recently completed issue against its specification, changed files, source evidence and counterexamples. Run relevant available checks. Report findings with severity, location, reproduction and impact, plus untested risks. Do not modify the project.

## Planning check

On 2026-12-18 a local documentation check matched the original README SHA-256, resolved relative links and headings, parsed the JSON examples and confirmed one ready task, an acyclic register and seven detailed tickets. Haversine controls gave 2.6824006″ and 3.4630497″. The supplied JD values round to the selected seconds under the UTC assumption. On local Node, ordinary numeric decoding collapsed the two ID1 tokens to one number. The product test must catch that failure through the URL boundary.

A desk walkthrough started 0001 with one normalized position and no optical seed. A delayed v1 could add history without displacing v2. The real 46458 texts match, so the changed-position control uses separate synthetic data. A failed image left the measurement and source usable. Rewinding from 23:10 to 07:59 required resetting search, scale, selection and pending reads as well as removing the optical point. Independent review found no critical or high issues. Its four medium and two low findings clarified repeat searches, independent named requests, incomplete replies, the import-to-browser path, time evidence and task order. These are design checks. No application or user study has run.

Removed three early costs from the delivery path to A. Streaming adds little before reliable version capture, a survey background requires image registration before it helps and model extraction needs a measured deterministic baseline. Remaining uncertainties are documented historical availability, per-exposure image verification and reuse rights. The earlier case archive was absent. Its original trigger logic could not be inspected. [A1](docs/acceptance.md#case-a) tests the independent path directly.
