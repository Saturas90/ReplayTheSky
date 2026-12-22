# Sources and evidence

All links and retrieval observations in this note are dated **2026-12-18**. “Observed” means an unauthenticated HTTPS request during planning. “Documented” describes provider guidance. “Frozen” refers to the small historical selection in [acceptance](acceptance.md). Live counts, order and rendered bytes can change. No provider payloads or images were checked in.

## NASA General Coordinates Network

**Documented.** [Circulars](https://gcn.nasa.gov/circulars) are authored reports. The [archive](https://gcn.nasa.gov/docs/circulars/archive) derives groups from subjects, including moderator adjustments. A group suggests where to look. It can miss a second name or change later. [Corrections](https://gcn.nasa.gov/docs/circulars/corrections) have version history. Coverage depends on reporting teams, instrument pointing and editorial delay. Silence says nothing about the brightness of a source.

**Observed.** GET [44075.json](https://gcn.nasa.gov/circulars/44075.json) returned a JSON object. A literal subset is

```json
{"circularId":44075,"createdOn":1774153952742,"eventId":"EP260321a","format":"text/plain"}
```

Read raw bytes using [ADR-003](architecture.md). Map to GCN Circular `"44075"`, created at `2026-03-22T04:32:32.742Z` (Unix milliseconds), with a provisional group hint. Preserve `subject` and `body` separately where permitted. The response has no explicit `version` or `editedOn`. Record both as unknown. Do not equate omission with v1. A versioned copy of the same original can be linked after matching payload and provenance. Exclude mutable archive enrichments such as group and bibliographic metadata from the version payload digest. Preserve them as separately dated facts. Include the exact decoded subject, body, format and source revision metadata in a deterministic digest of the publication.

[46458.json](https://gcn.nasa.gov/circulars/46458.json) returned v2 with creation and edit milliseconds. [46458/1.json](https://gcn.nasa.gov/circulars/46458/1.json) also returned HTTP 200, version 1. Subject and body compared equal. A retrieval now can fill an archive gap without manufacturing a historical local receipt. Keep the **v2-only** test separate. [Case B](acceptance.md#case-b) covers both. Test status and returned ID/version before relying on this route for other reports.

| Condition | Import result |
| --- | --- |
| Missing or mismatched document ID, malformed object | Record a failed receipt. Never use a requested ID as a replacement. |
| Missing group, dates or body in older records | Preserve usable fields and explicit gaps. Missing body yields no extracted measurements. Unknown availability cannot enter strict replay. |
| Unknown format, unit or field | Record path and extraction gap, retain permitted raw data. Never render HTML or coerce an unfamiliar unit. |
| Revised text, missing edit date | Keep the version. Exclude from strict public replay until there is dated evidence for that version. A real receipt can support the received clock. |

### Bounded extraction

Use a versioned grammar for explicit event tokens, scoped instruments, labelled decimal degree pairs with a nearby radius and unit, numbered citations including lists, and object plus dated band measurements. Segment clauses before assigning polarity or uncertainty. Store UTF-8 byte ranges [start, end) in the exact decoded field, including separate spans for context. Validate by slicing. For citation lists, a comparison ends the list only when its connector leads directly to another numbered citation. An adjective such as “similar” alone is not a boundary. In normalized fixtures identify the authored paraphrase and original paragraph separately. Never invent original offsets.

- Paraphrase of [44075](https://gcn.nasa.gov/circulars/44075), body, FXT ground analysis. “FXT located the source at RA 149.9287 deg, Dec +0.4177 deg (J2000), radius about 10 arcsec at 90% confidence.” Anchor the instrument, coordinate pair, frame label and approximate radius clause to one position. Retain the report's statistical and systematic qualification where available. A detached radius between two instruments stays unassigned.
- Paraphrase of [44084](https://gcn.nasa.gov/circulars/44084), identification and photometry paragraphs. “ZTF26aaonmha is a candidate. On 2026-03-22 at 07:35:25 it measured g = 19.7 ± 0.2 mag. The earlier r exposure gave only a limit of 19.6 mag.” Anchor the proposed link to the first clause, the detection description to the second and a separate upper limit to the third. Resolve “it” only for a single in-scope subject. Two possible subjects, plans or a comparison yield unresolved text. Retain the Rubin warning with its own subject.

Preserve disagreement. [44068](https://gcn.nasa.gov/circulars/44068) gives WXT trigger 12:30:18 UTC while 44075 gives 12:23:07 on March 21. Keep both statements and mark the discrepancy. Neither changes the publication sequence or prevents a location search. A statement that no counterpart was known yet does not rule out a later detection.

Recorded Circulars and WXT Notices use the bounded [recording contract](issues/ISSUE-0030/kontext.md#user-guide). Local receipt and synthetic delivery use separate clocks. Neither establishes earlier historical availability.

### Discovery and resumption

A uses attributed facts offline. B accepts selected decimal IDs and local files through the same decoders. For discovery, read a bounded window of [archive pages](https://gcn.nasa.gov/circulars), parse only validated same-site Circular links and fetch the corresponding JSON. Page links with `page`, `limit` and `view=index` were observed. Treat markup as an unstable adapter. Test against a frozen page, fail visibly on drift. Start at the newest page, overlap the previous successful window and recheck tracked IDs in a rotating batch for edits. Store page fingerprints, IDs seen, failed requests, revision gaps and last complete window. Repeat a moving boundary until stable within budget. A cap, missing previously seen anchor or changed page during resume leaves a partial window for the next run. Restart at the head after interruption. Never infer completeness from successive numbers. Fetch referenced missing versions explicitly where available. Keep gaps if the archive only returns the latest.

The local workspace implements explicit number imports and recent archive checks with consent to retain results. Requests use the fixed HTTPS provider and public IPv4. The importer keeps receipts, verified revisions, request outcomes and a checkpoint locally. Resume restarts an interrupted archive check at the head and preserves prior verified evidence. The window is bounded to two pages and the shared document budget. Overlap and stable pages support only that window, while missing anchors, changed pages, exhausted budgets and unresolved versions remain visible as partial work or gaps. Adjacent numbers do not establish coverage. Scripted transport and synthetic markup tests cover selection, failures, recovery and archive confirmation. Live JSON ingestion has not been verified.

The workspace labels the current checkpoint separately from historical replay. An incomplete capture can have a saved revision containing only published reports. Pending requests and boundaries remain visible.

C can reduce polling latency. [Circular subscriptions](https://gcn.nasa.gov/docs/circulars/subscribing) publish corrections on `gcn.circulars`. [Notices](https://gcn.nasa.gov/docs/notices) use mission-specific machine schemas, for example [Einstein Probe WXT](https://gcn.nasa.gov/missions/einstein-probe) on `gcn.notices.einstein_probe.wxt.alert`. Test its trigger namespace, localization and revision semantics separately. [Kafka setup](https://gcn.nasa.gov/quickstart) requires credentials. Persist topic, partition and offset with durable capture before acknowledgement, reconnect with backoff, resume with overlap and deduplicate. Reconcile Circulars with HTTP and Notices with their own available archive. Flag retention gaps. A later retrieval cannot restore the original arrival time.

### Attribution

Follow [GCN guidance](https://gcn.nasa.gov/docs/code-of-conduct). Link to each report, retain version and use ADS records where assigned, e.g. [44068](https://ui.adsabs.harvard.edu/abs/2026GCN.44068....1H/abstract), [44075](https://ui.adsabs.harvard.edu/abs/2026GCN.44075....1H/abstract) and [44084](https://ui.adsabs.harvard.edu/abs/2026GCN.44084....1A/abstract). Resolve pending bibliographic IDs on refresh. Avoid duplicating entire publications, author contact fields or unreviewed content in fixtures.

## Fink Science Portal and ZTF

**Documented.** The [Fink broker](https://doc.ztf.fink-broker.org/services/search/getting_started/) exposes a REST database of [aggregated fields](https://doc.ztf.fink-broker.org/developers/schemas/) derived from [ZTF alerts](https://www.ztf.caltech.edu/ztf-alert-stream.html). The [public survey](https://www.ztf.caltech.edu/ztf-public-releases.html) samples the northern sky. Cadence, visibility, processing cuts and database updates limit completeness. Availability in this database may lag an alert. No per-row publication guarantee was found in the selected columns.

**Observed.** These GET requests returned HTTP 200 without keys. Use the links to repeat the small probes.

| Request | Observation and interpretation |
| --- | --- |
| [Cone](https://api.ztf.fink-portal.org/api/v1/conesearch?ra=149.9287&dec=0.4177&radius=10&output-format=json) | One object, ZTF26aaonmha, also the historical fixture count. The returned row has `i:candid` 3416185135315015009, `i:fid` 2 and `d:nalerthist` 24. This is a later representative. Never use it to reconstruct March membership or as the first measurement. |
| [Object history](https://api.ztf.fink-portal.org/api/v1/objects?objectId=ZTF26aaonmha&columns=i:candid,i:jd,i:fid,i:magpsf,i:sigmapsf,i:ra,i:dec&output-format=json) | 24 rows. Both selected historical detections match the [frozen values](acceptance.md#case-a). This narrow probe omits object ID in the rows. Request `i:objectId` too in B, validate against a single requested object and keep request lineage. Do not depend on row order. |
| [Template](https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha&candid=3367316265315015017&kind=Template), [Science](https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha&candid=3367316265315015017&kind=Science), [Difference](https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha&candid=3367316265315015017&kind=Difference) | PNG signatures, respectively 3,580, 4,098 and 4,100 bytes. Science for March 26 and the default latest returned different SHA-256 digests from March 22. These checks do not prove image identity. |

[Cones](https://doc.ztf.fink-broker.org/services/search/conesearch/) take radius in arcseconds, maximum documented 18,000″. `v:separation_degree` is in degrees. Use the much smaller [science rule](event-correlation.md#search-and-attachment). A cone creates lookup work for **each** distinct returned object, regardless of provider order. A report naming an object can independently request history without a cone. Coalesce identical requests within one import while retaining both causes. On a new explicit sync, revalidate or refetch the selected cones and histories within the same request budget, including previously empty results. Keep earlier replies pinned to their receipts. A retry of the same sync resumes its work. Save empty, truncated, partial and failed replies separately. Record the covered time interval and any missing pages. Report uncertain completeness to the matcher. No object found, confirmed coverage gap, processing pending, access denied, provider error and a measured upper limit are distinct. Unknown coverage remains unknown.

A saved lookup exposes request progress, missing pages, failed attempts and quarantined responses alongside usable responses. Request completion does not establish survey coverage. A partial response can support its usable rows while gaps remain. Earlier pinned handles retain their own incomplete state after a retry. The cutoff identifies the sealed prefix, including starts and failures. `receivedAt` is the latest usable response time or null when none exists, so a start or failure is not presented as a receipt. A completed empty page without rejected rows is usable evidence for that page. An empty truncated or continuing page remains incomplete and cannot establish an empty result. An empty page does not establish that the entire search is empty. Reading a saved state does not advance it. See [exact receipts](issues/ISSUE-0028/kontext.md#verification).

A single raw row excerpt from the object probe illustrates the boundary.

```json
{"i:candid":3367316265315015017,"i:dec":0.4184451,"i:fid":1,"i:jd":2461121.8162615998,"i:magpsf":19.699455,"i:ra":149.9287041,"i:sigmapsf":0.175448}
```

Keep the exact integer token as text. Scope `objectId` to ZTF objects and `candid` to ZTF detections. No archive revision sequence is assumed. Record request, retrieval and response digest. Flag changed scientific fields for the same detection, preserve both. The [ZTF field guide](https://zwickytransientfacility.github.io/ztf-avro-alert/schema.html) gives J2000 degrees, JD at exposure start, filter IDs 1/2/3 for g/r/i, PSF magnitudes and 1σ errors. Retain sign (`isdiffpos`), processing ID and quality fields such as `drb` when returned, with schema and model context. Unknown `fid=99` stays raw with unknown band and cannot uniquely support a g match. Invalid Dec or lossy ID quarantines the row. Preserve absent errors and signs. Check current REST field definitions against a matching alert packet before interpreting sign or applying model cuts. The selected response lacks a time scale. Assuming UTC for both rows, the first JD rounds to the time in 44084. The March 26 JD matches the supplied case value to a second. That report contains only the first g observation. Verify the survey time convention before strict live time matching.

### Image binding

[Cutout documentation](https://doc.ztf.fink-broker.org/services/search/imagesearch/) specifies that omitting `candid` returns the latest alert. Require exact provider, object, detection and kind on every request and cache key. Store request, binding evidence, band, exposure or reference epochs if known, fetch and independent availability times, SHA-256, media type, dimensions and rendering/stretch. A template can combine epochs. Compare photometry using the measurements. Independent preview stretches cannot establish a brightness change.

The [Science FITS probe](https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha&candid=3367316265315015017&kind=Science&output-format=FITS) gave 63 × 63 pixels with no ID, date or WCS in the primary header. B must qualify the adapter against a small independently keyed [archived alert](https://ztf.uw.edu/) or equivalent trusted per-detection manifest. Match native pixel arrays by kind after decoding equivalent FITS data, accounting for orientation and invalid pixels. Save the verified digest-to-detection mapping and generate local previews from those verified bytes. A direct keyed packet with all three cutouts can supply the trio if the portal cannot be checked. Never scan an entire survey for this. A URL alone, different hashes or plausible PNG bytes cannot clear a mismatch. Show “Unverified image” and the source link until resolved. A complete B requires an actual verified trio.

For the qualification test, two direct public programme 1 IRSA packets were checked offline against independently decoded native arrays. The [evidence](issues/ISSUE-0014/kontext.md#direct-irsa-qualification) and [guide](issues/ISSUE-0014/qualification.md) record the bounded retrieval, sources and limits. This does not qualify Fink PNGs or establish historical availability. Skip the large nightly archives. The explicit local IRSA demo uses these two packets for both verified trios on a [synthetic schedule](ui-demo.md). Keep archives and previews private.

### Distribution and limits

Credit ZTF and [Fink](https://doc.ztf.fink-broker.org/) including the broker's recommended citation. Check the programme, packet and image terms separately for local retention, derived previews and redistribution. Public access alone does not establish those rights. Use an attributed, independently written selection of the supplied case facts and labelled synthetic transport, delays and raster controls offline. Do not bundle raw responses or provider images without documented permission. Keep permitted private downloads outside version control. Where retention is restricted, store permitted references and declare the replay gap. Verify terms before public screenshots.

For both sources use [ADR-006](architecture.md) budgets. Initial **client choices** are ten documents or objects per batch, two archive pages, 10 s per request and at most two retries for transient timeouts, 429 and 5xx. Honour Retry-After or use exponential backoff with jitter. Defer beyond the run budget. Stop on access denial, format drift or oversize. Cache by complete request and representation, support validators if supplied and log freshness. No billable access, quota or latency guarantee is assumed. Recheck service policies before scheduled use.

## Optional adapters

- [Rubin through Fink](https://doc.lsst.fink-broker.org/services/api/conesearch/) uses `diaObjectId` for the object and [`diaSourceId` for cutouts](https://doc.lsst.fink-broker.org/services/api/imagesearch/). Test one exact long ID, mask and variance planes, and `midpointMjdTai` against a time reference. This southern survey has a different footprint and template history. [Public alerts and data rights](https://rubinobservatory.org/for-scientists/data-policy) differ from restricted archive products. Check the selected product before retaining or sharing it.
- [CDS HiPS2FITS](https://alasky.cds.unistra.fr/hips-image-services/hips2fits) can supply historical context. Verify a known sky coordinate through the returned WCS and record survey, footprint, epochs, credits and reuse terms. If epochs or orientation are unknown, label the field as undated context and keep it separate.
