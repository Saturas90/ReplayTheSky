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

Selected imports, explicit Fink refresh, saved revisions and qualified image display are already available. Network access, costs and external notification delivery need separate authorization. Optional Rubin, horizon and distance ideas remain in C2 and C4 outside these issues.

| Goal | Issues |
| --- | --- |
| Receive Circulars and WXT Notices | 0030–0033 |
| Query and refresh Fink automatically | 0034–0035 |
| Record exact-version availability and gaps | 0028–0029 |
| Reassess observations and corrections | 0036 |
| Notify after false-alarm evaluation | 0038–0039 |
| Retrieve bound observation images | 0040–0041 |
| Extract unresolved text optionally with AI | 0042–0043 |
| Measure lead against public mentions | 0027, 0037 |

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
| ISSUE-0027 | Define and test the [offline availability and lead protocol](docs/issues/ISSUE-0027/protocol.md) using frozen examples and [evaluation limits](docs/acceptance.md#evaluation-after-b). Distinguish corrected versions and unknown arrival | DONE | P2.1 | S | 0023 | C |
| ISSUE-0028 | Record [exact-version receipt evidence and clock provenance](docs/issues/ISSUE-0028/kontext.md). A missing version cannot inherit another version's time | DONE | P2.1 | M | 0027 | C |
| ISSUE-0029 | Show [capture gaps and failures](docs/issues/ISSUE-0029/kontext.md) alongside availability. An interrupted recording remains visibly incomplete after restart | DONE | P2.1 | S | 0028 | C |
| ISSUE-0030 | Automatically replay [recorded Circulars and separate WXT Notices](docs/issues/ISSUE-0030/kontext.md). Duplicates and reconnect gaps remain observable | DONE | P2.1 | M | 0029 | C |
| ISSUE-0031 | Compare recorded reception with [archive polling](docs/issues/ISSUE-0031/kontext.md). Report latency and gaps separately without claiming completeness | DONE | P2.1 | S | 0030 | C |
| ISSUE-0032 | With explicit consent enable automatic live Circular and WXT Notice capture with separate schema and version checks. Persist each message and offset before acknowledgement and recover after interruption | BACKLOG | P2.1 | M | 0031 | C |
| ISSUE-0033 | Compare live and HTTP polling latency for the same Circular revision and determine whether live is earlier. Compare WXT with its own archive where available. Report gaps separately without backdating | BACKLOG | P2.1 | S | 0032 | C |
| ISSUE-0034 | Automatically run bounded Fink lookups only for new authorized events with a valid cone or name. Empty or invalid authorization makes no request. Replay and reads never initiate requests | BACKLOG | P2.1 | M | 0030, 0013 | C |
| ISSUE-0035 | Automatically refresh Fink after empty or populated results with bounded retries and visible failure and staleness. Preserve exact IDs and receipt times separately from manual refresh | BACKLOG | P2.1 | S | 0034 | C |
| ISSUE-0036 | Automatically update the current assessment on new evidence, corrections and withdrawals without reselection and make the change traceable. Reopening an earlier pinned revision yields its original result | BACKLOG | P2.1 | M | 0035, 0017 | C |
| ISSUE-0037 | Evaluate independent prospective held-out events under 0027. Lead is first explicit public mention of the same association minus first reproducible eligible suggestion. Require strict availability, show coverage denominator, exclusions and evidence bounds. No A/B or synthetic measurements or discovery claims | BACKLOG | P2.1 | M | 0033, 0036 | C |
| ISSUE-0038 | Predeclare the interesting candidate selection rule and measure false alarms per covered UTC day on adjudicated held-out cases. Account for duplicates and withdrawals | BACKLOG | P2.2 | S | 0036 | C |
| ISSUE-0039 | Enable notifications after separate authorization using the same frozen selection rule as 0038. Repeated candidates deduplicate and withdrawals produce an explicit update | BACKLOG | P2.2 | M | 0038 | C |
| ISSUE-0040 | Qualify automatic observation image retrieval against [exact binding](docs/data-sources.md#image-binding) and rights. A mismatched exposure or unresolved rights shows no image | BACKLOG | P2.2 | S | 0035, 0015 | C |
| ISSUE-0041 | Automatically fetch and display qualified images. A failed or unqualified retrieval leaves an explanatory state | BACKLOG | P2.2 | M | 0040 | C |
| ISSUE-0042 | Compare optional extraction for unresolved text with rules on held-out examples. Measure recall and false links with cited spans and inert untrusted text | BACKLOG | P2.3 | S | 0027 | C |
| ISSUE-0043 | Offer qualified optional model extraction for unresolved text with cited spans and a model-free path. Model output cannot authorize actions or confirm associations | BACKLOG | P2.3 | M | 0042 | C |

A task moves from BACKLOG to READY only when every prerequisite has evidence and required inputs are available. Claim it as IN_PROGRESS, submit it for REVIEW after checks and mark DONE only on acceptance. Return review failures to IN_PROGRESS. Record concrete impediments as BLOCKED, then reassess readiness when resolved. Reopen on invalidated evidence. Never recycle IDs.

### Sequence and ownership

Take the highest priority ready task. Within conditional C, P2.1 precedes P2.2 and P2.3, then prefer the critical path and use the lowest ID for remaining ties. Run one experiment at a time. The measurement path runs 0027 → 0028 → 0029 → 0030 → 0031 → 0032 → 0033 → 0037 and also 0030 → 0034 → 0035 → 0036 → 0037. Notifications, images and model extraction do not block measurement. Historical A and B sequencing is in [project history](docs/project-history.md#sequence-and-ownership).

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

[Clocks](docs/issues/ISSUE-0019/kontext.md#stand), [Rust audit](docs/issues/ISSUE-0025/kontext.md#stand), [recovery](docs/issues/ISSUE-0020/kontext.md#stand) and [guide](docs/issues/ISSUE-0022/kontext.md#stand) passed. [B verification and limits](docs/issues/ISSUE-0023/verification.md) complete. [Rust maintenance](docs/issues/ISSUE-0026/kontext.md) and the [offline protocol](docs/issues/ISSUE-0027/kontext.md#stand) passed. [Exact receipt evidence](docs/issues/ISSUE-0028/kontext.md#acceptance) passed. [Capture gaps and failures](docs/issues/ISSUE-0029/kontext.md#acceptance) passed. [Recorded replay](docs/issues/ISSUE-0030/kontext.md#acceptance) passed. [Polling comparison](docs/issues/ISSUE-0031/kontext.md#acceptance) passed. ISSUE-0032 requires explicit consent.

Historical delivery evidence is preserved in [project history](docs/project-history.md).

### Implementation prompt

> Read AGENTS.md and PROJECT_PLAN.md in the current ReplayTheSky checkout. Implement the next eligible issue in register priority order. Follow its contracts, run its checks and counterexamples, review the result and update the register and evidence. Leave unrelated work intact. Do not publish.

### Review prompt

> Read AGENTS.md and PROJECT_PLAN.md in the current ReplayTheSky checkout. Independently review the most recently completed issue against its specification, changed files, source evidence and counterexamples. Run relevant available checks. Report findings with severity, location, reproduction and impact, plus untested risks. Do not modify the project.

## Planning check

The original [planning check](docs/project-history.md#planning-check) is preserved with the historical evidence.
