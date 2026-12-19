# Correlation and replay

A search result, a reported claim and a physical explanation answer different questions. Persist them as distinct, directed relations. The rules below define version `point-1`. Thresholds are working choices for small, stationary point-source cases. See [source contracts](data-sources.md), [record identities](architecture.md) and [counterexamples](acceptance.md#case-c).

## What was knowable

A dataset pins source receipts, extraction rules, parameters, conversions and any synthetic schedule. Keep the sky chronology (trigger, exposure start, interval and follow-ups) alongside the knowledge chronology (publication, revision, receipt, processing and assessment). Changing the plotted axis never changes which evidence is eligible.

| View | Earliest eligible instant of a fact at cutoff T |
| --- | --- |
| Strict public | The upper bound of a documented public release time for **that exact version**, or an evidenced public capture by that time. A later edit requires its own bound. Never infer one from observation time. |
| Strict received | First evidenced successful local capture of the exact fact, including a recorded request and its response where applicable. A retrospective run on those bytes describes what could have been derived. Show an actual past application decision only from an already published local run. |
| Synthetic strict | Apply received rules to an isolated, explicitly labelled schedule. Replace receipt times only for scheduled items. Unscheduled items are absent. |
| Reconstruction | Group reports by known publication or revision and allow archive photometry by exposure time when availability is unknown. Mark inferred items, present-day lookup bias and gaps in every dependent conclusion. Keep undated versions and images in a separate present-day inspection view. Never score a lead here. |

Use inclusive `availableBy <= T`. An exact millisecond timestamp is an instant. Where a time is truncated or rounded, store its interval and rounding convention. Require the entire possible interval to have elapsed. Exclude unknown scale, ambiguous date, unbounded availability or missing version evidence from strict use of that time. A verified receipt can date a record even when the observation time is unknown. In that case withhold any inference requiring the latter. An archive edit timestamp dates only the edited version. Document existence may be known before its text. Show a missing-version marker only with eligible evidence of that existence. A future revision cannot itself create an earlier marker.

**Time and units.** One core module preserves source spelling, precision, scale, unit and conversion version next to normalized values. Use UTC for display, explicit offsets for input, a continuous TAI timeline for comparisons and integer ticks with outward rounding for bounds. Represent Julian dates as day plus exact fractional text. MJD = JD − 2400000.5 in the same scale. UTC days can contain a leap second. Split at the correct midnight or JD noon, never use a fixed TAI offset or parse a bare MJD as UTC. Pin the [IERS offset table](https://hpiers.obspm.fr/iers/bul/bulc/Leap_Second.dat) and compare conversions with independent [IAU SOFA reference examples](https://www.iausofa.org/cookbooks) (checked 2026-12-18). Reject unsupported dates outside table coverage for strict comparisons. Implement only covered scales when needed. A accepts explicit normalized UTC fixtures. Resolve Rubin TAI before enabling its adapter. Angles enter the core in degrees, uncertainties in arcseconds, trigonometry in radians. A missing value never becomes zero.

## Decision table

| Question and relation | Evidence sufficient for the indicated technical action | Withhold or oppose | Result |
| --- | --- | --- | --- |
| Same document version? `repeats` | Same provider, document, revision and canonical payload from [M2](architecture.md#m2--version-and-identity-rules) | Different number means separate report. Same revision with changed payload is a conflict. Unordered variants cannot automatically replace each other. | Duplicate receipt, distinct version, conflict or unresolved |
| Same discussion? `discusses` | Explicit unnegated pairing in the subject with contextual references, or a scoped event ID in a direct observation statement | Comparison, bare citation, subject grouping alone, ambiguous pronoun or different suffix supplies no identity. A denial applies to its specific target. | Discusses, references, disputes or unresolved |
| Same measurement? `describes` | Exact compatible detector key or a unique eligible match under the attachment rule below | Wrong namespace, conflicting attributes, missing discriminator or tie. Keep the author's description even on failure. | Attached, none, ambiguous or conflict |
| Common transient? `candidateFor` | Independently assess a specific pair using compatible position, observation context and quality | Unsupported geometry, contradictory timing or sign, retraction, other candidates and uncertainty can limit or remove support. | Open proposal, additional evidence, disputed, rejected or withdrawn |

Exact lookup comes first. Scope trigger keys to mission and documented instrument namespace, preserve leading zeros, letter case and suffixes. Trim surrounding layout whitespace. Permit only the documented GRB spacing variant between prefix and digits. Keep EP names, ZTF object tokens and decimal detection strings otherwise exact. Read complete GCN number lists, including `GCNs 44068, 44075` and `GCN Circ. 44084`. A shared object can host separate episodes. A link from A to B and another from B to C cannot create A to C. Collapse repeated citations to a single evidence origin.

## Search and attachment

1. **Generate work.** For each eligible stationary transient localization in the supported equatorial J2000 convention with a finite circular radius `0 < r <= 20″`, create a query at its own centre with radius r. The working cap covers the initial and refined FXT circles while excluding the much less selective WXT search. The cap trades completeness for a bounded pilot. Preserve larger regions for display. Do not query for an unknown frame, ambiguous unit, unsupported region, moving target, probability map or unknown radius. Log the reason. A lone refined report is sufficient. Record origin, instrument, time, parameters and policy. A refinement can shift the centre, so issue new work. No optical name is required.
2. **Expand.** For each returned object obtain eligible individual detections. In strict runs use only a captured eligible cone response and its eligible follow-ups, or run the cone against an independently frozen, time-filtered local detection set. Never take names from today's cone and filter only the returned history. A named lookup is a separate origin. It cannot retroactively populate an earlier cone. Unanswered work stays pending. A completed empty cone makes no claim about exposure depth.
3. **Attach a mention.** Require the same object and, when provided, an exact scoped detection key. Validate supplied time, band and photometry even with a key. Without a key require a documented observation time and known matching band. For the case's second-rounded UTC start use `[t − 0.5 s, t + 0.5 s)` and compare original precision when available. Resolve half-ties toward later seconds. Other known resolutions use the source's interval, including truncation if specified. Unknown precision, unmatched time reference or partial overlap of uncertain bins leaves the match open. For comparable magnitudes require intersecting reported uncertainty intervals when both exist, allowing the reported decimal rounding. Missing optional photometry cannot break a tie. For an inferred match require complete coverage of the relevant time bin within the declared dataset and no equally viable incomplete match. A known missing page or uncertain coverage of that bin leaves uniqueness open. A frozen test can establish uniqueness only within its stated selection. Zero matches stay unresolved. Conflicting explicit keys or attributes produce a conflict, never nearest-time substitution.
4. **Compare directions.** Use unit vectors `u = (cos δ cos α, cos δ sin α, sin δ)` and `atan2(norm(u × v), u · v)`, converted to arcseconds. Validate inputs before projection. Accept RA in [0°, 360°), normalize a documented 360° endpoint to 0°, allow Dec in [−90°, 90°]. At a pole RA is immaterial to distance. Use full precision for the inclusive circle test. The test oracle tolerance is not a radius extension.
5. **Interpret.** Display central containment `d <= r`. When both circular bounds are known also report footprint overlap `d <= r1 + r2` with each confidence and error model separately. An outside centre with overlap keeps an uncertain alternative for supplied pairs. A narrow query may miss such neighbours. Never combine unlike confidence levels into a probability. A missing optical uncertainty permits only a labelled central comparison. No supported primary radius means no claim of containment. A new measurement supersedes an earlier preferred position only with an explicit same-instrument refinement or revision. Preserve rival solutions and the rationale for each.

**Evidence policy.** For the X-ray pilot, tag optical data before all credible triggers as prior activity and those after all as potential follow-up. Overlap with disputed trigger times leaves timing unresolved. A large delay alone cannot exclude a follow-up. A measurement outside a specifically asserted exposure interval cannot describe that exposure. Show band-specific change and errors, prior detections and limits, other nearby sources, subtraction sign, reported quality and artefact warnings when present. Unknowns limit the explanation. Flag inconsistent sign or an explicit artefact for that detection. A caution about Rubin cannot reject a ZTF row. Calibrated source-density models, motion, population priors and automatic classification are deferred.

## Deterministic evaluation

```text
evaluate(dataset, mode, clock, T, rules):
    prefix = eligible individual inputs(dataset, mode, clock, T)
    versions = resolve revisions and conflicts within prefix
    facts = extract version-bound claims, observations and disavowals
    cases = rebuild discussions and eligible lineage from facts
    requests = positions(facts) union namedLookups(facts)
    responses = eligible responses attributable to requests within prefix
    detections = expand histories or query prefix-local detections
    attachments = resolve each measurement mention against detections
    for each explicit or spatial pair, including previously supported pairs in prefix:
        collect independent reasons, counterevidence and unknowns
        append a decision if the assessment changes
    return canonical snapshot with eligible evidence and request states
```

Reconstruct previous decisions by sweeping **eligible** change instants in order. Batch simultaneous facts before evaluating. Use canonical scoped identities and source anchors for tie-breaking, independent of ingestion sequence. A query is a value here. Network execution belongs outside replay. A cached answer needs the same authorization, request scope and visibility as a fresh answer.

| From | Change | New assessment |
| --- | --- | --- |
| Unresolved | Compatible centre and plausible timing | Proposed |
| Proposed | Further independent observation or explicit report support | Supported, physical cause still open. Identify reported support separately from independent measurements. |
| Any active proposal | Credible contradiction or conflicting revision | Disputed, show both sides |
| Any | Definitive failure of a specified rule, such as disjoint known bounds for the circle test | Rejected under that rule only |
| Previously active | Sole support superseded, retracted or lost | Withdrawn with previous reasons and effective time |
| Any | New eligible evidence, corrected scope or pinned rule change | Reassess, preserving earlier run and linking the replacement |

Resolve explicit withdrawals of claims before assessing remaining evidence. If a valid independent case remains, remove only the withdrawn support. Conflicts take precedence over a fresh positive suggestion. Keep alternatives in the same category tied. Present supported then proposed then disputed, with stable scoped keys for display within a group. Keep unresolved, rejected and withdrawn history accessible outside the suggestion list. No calibrated probabilities.

## Example explanation

At 08:01 UTC in the [synthetic test](sky-map-and-replay.md#guided-replay), show “The g-band detection is 2.68″ from the refined FXT centre, inside its approximate 10″ circle. Its position error is unknown. This is a possible counterpart. The delivery time is simulated.” Open the candidate, then the measurement or FXT position, then its dated source. The corresponding illustrative record is

```json
{
  "rule": "point-1",
  "clock": "synthetic-received",
  "cutoff": "2026-03-22T08:01:00Z",
  "source": {"circularId":"44075","version":null,"fixtureRevision":"A1","anchor":"FXT ground analysis"},
  "centreDeg": [149.9287,0.4177],
  "radiusArcsec": 10,
  "approximate": true,
  "confidence": 0.9,
  "detection": {"provider":"ZTF","objectId":"ZTF26aaonmha","candid":"3367316265315015017","positionDeg":[149.9287041,0.4184451],"band":"g","mag":19.699455,"sigmaMag":0.175448},
  "separationArcsec": 2.6824006,
  "reasons": ["inside-reported-circle","after-trigger"],
  "limits": ["optical-error-unknown","synthetic-delivery","uncalibrated"],
  "opposingEvidence": [],
  "assessment": "proposed",
  "physicalIdentity": "open"
}
```

The fixture revision identifies the frozen selection. It makes no claim about an undocumented provider version. The 90% value describes the FXT region only.
