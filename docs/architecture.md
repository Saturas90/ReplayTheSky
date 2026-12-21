# ReplayTheSky architecture

The first useful result is a position search that can run before anyone names an optical counterpart. The same calculation must explain a point in the browser, survive a corrected report and disappear at an earlier cutoff. This drives the boundaries below. The [register](../PROJECT_PLAN.md#task-register) distinguishes delivered work from planned work. Documentation links were checked on 2026-12-18. No timings are benchmarks.

The browser entry uses the Rust service and shared TypeScript UI. See [UI demo](ui-demo.md) for setup. The alternatives below record the historical decision.

## ADR-001 · Rust replay with a TypeScript browser

Compare one journey at the single-user load in ADR-006. Select a map point, rewind the case, select a light-curve point, open its image and follow the evidence to a source version. A delivers the case before B adds the map.

| Criterion | Strict TypeScript | Rust |
| --- | --- | --- |
| First case and interaction | A CLI and HTTP handler call the same library. A small browser bundle renders typed snapshots. Selection, zoom and history need only DOM events and SVG. | A library powers a CLI and a server rendering HTML and SVG. A small JavaScript client would request fragments on selection and rewind, handle zoom and update history. Each fragment needs a stable contract for focus, links and state. |
| IDs, units and errors | Branded strings, tagged quantities and discriminated results make downstream mistakes visible to the compiler. Network inputs still require runtime validation and exact tokens. | Newtypes, enums and exhaustive `Result` handling are stronger defaults. A custom Serde visitor can read string or unsigned integer IDs exactly. Browser output still needs strings and explicit units. |
| Libraries and numerical risk | [Zod](https://zod.dev/) provides stable schema validation. [lossless-json](https://github.com/josdejong/lossless-json) preserves numeric spelling. Native vector math suffices for angular distance with independent controls. [decimal.js](https://github.com/MikeMcl/decimal.js) offers typed arbitrary precision if decimal tests require it. | Serde and a small HTTP/template stack cover ingestion and rendering. [sofars](https://docs.rs/sofars/latest/sofars/) offers SOFA-based astronomy routines including time scales, with additional licensing terms to review. Wider astronomy coverage would help advanced frame conversions. |
| Feedback and repair | Fast focused tests without a native rebuild, plus a separate type check. Shared schema changes expose both ends of a generated patch. A type assertion can bypass that protection, so retain negative runtime tests. | Cargo tests and compiler diagnostics constrain repairs well. Cold dependency compilation and relinking add work. Playwright would drive the real server and verify fragment swaps, zoom, Back and exact evidence links across the language boundary. |
| Installation and load | Node, locked npm dependencies and local assets. One process on a laptop, later a small Linux container with a data volume. A few thousand rows and user-paced requests favour a short path to the browser. | A native binary plus assets simplifies deployment, though each target needs a build and browser tests need tooling. CPU throughput could matter for bulk archive scans. Both options wait on the same limited provider requests. |

The owner's choice of **Rust** supersedes the original single-language preference from ISSUE-0002 onward. The Rust library owns evidence, scientific decisions and replay. The local service sends only the eligible view to the strict TypeScript client, which renders it and handles interaction. Keep the accepted TypeScript position probe as an independent compatibility reference. Add new scientific rules in Rust.

## ADR-002 · Local toolchain and tests

The project `.npmrc` sets `strict-allow-scripts=true` without changing global npm settings. In `package.json`, `allowScripts` permits the `esbuild@0.28.2` postinstall script and denies the install script of `fsevents`, an optional prebuilt macOS module. See the [npm project configuration](https://docs.npmjs.com/cli/v11/configuring-npm/npmrc/#per-project-config-file).

Use Rust 2024 and Cargo with the committed lockfile for the library and local service. Use [Node 26 LTS](https://nodejs.org/en/about/previous-releases), npm with its lockfile, strict TypeScript ESM, Node’s native TypeScript support for the reference probe and esbuild for the browser. Run `tsc` independently of transpilation, ESLint for unsafe patterns and Prettier for formatting. Pin compatible releases at first use after checking support, recent maintenance, advisories and licences.

Vitest shares the TypeScript modules and fixtures with the CLI. Add fast-check for reproducible generated cases and shrinking. [Playwright](https://playwright.dev/docs/intro) supports Node 26 and tests what a Chromium user can actually read and select. Install its browser during setup. Keep the offline path independent of provider access, accounts and model services. Reassess the runner if measured startup dominates focused tests or module resolution diverges from Node. Add browser engines when a supported interaction shows portability risk. [Acceptance](acceptance.md) owns acceptance contracts and command expectations.

## ADR-003 · One process with a pure core

For the Rust implementation the core and adapter paths below are relative to `crates/replay-evidence`. Its example entry points currently provide application wiring. Browser paths are relative to the repository root.

| Boundary | Owns | Excludes |
| --- | --- | --- |
| `src/core` | Typed evidence, one implementation of units, nulls, time scales, precision and day boundaries, geometry, [eligibility and correlation](event-correlation.md), reasons and ranks | I/O, ambient clock, provider syntax |
| `src/adapters` | [Provider contracts](data-sources.md), decoding, deterministic text extraction with spans, HTTP, fixture, database and file access | Scientific decisions |
| `src/app` | CLI and HTTP entry points, ports for sources and storage, transactions, scheduling, snapshot assembly | Alternative matching rules |
| `src/web` | [Controls, projection and rendering](sky-map-and-replay.md), navigation and accessible fallbacks | Direct source access, visibility and ranking decisions |

Keep identified inputs in `fixtures/` and independent expectations in `tests/`. Adapters implement application ports and supply core values. The core imports neither layer. The browser shares only transport types and validation.

**Boundary example.** An adapter receives bytes plus a receipt. It returns validated evidence or a rejection with a field path and reason. This illustrative subset shows a position request with no object ID and a detection tied to its source row.

```ts
type Cone = {
  origin: string
  raDeg: number
  decDeg: number
  radiusArcsec: number
}
type DetectionInput = {
  receipt: string
  rowPointer: string
  objectId: string
  candid: string
  observed: { raw: string, format: "JD", scale: "UTC" | "unknown" }
  filter: string | null
}
type Decoded<T> =
  | { ok: true, value: T }
  | { ok: false, path: string, reason: string }
```

Validate coordinate ranges and units before constructing domain values. Decode raw UTF-8 without rounding numbers. Rust reads exact tokens with Serde `RawValue`. The TypeScript reference uses lossless-json before Zod. Reject duplicate keys. Accept a decimal ID only from a digit string or the exact integer token, rejecting exponent, fraction and already converted JavaScript numbers. Keep namespaced IDs as strings through bound SQL parameters, SQLite `TEXT`, JSON, DOM selection and encoded URL parameters. Never call `response.json()` on provider records. Preserve raw decimal and time tokens before any scientific conversion. Map missing, invalid and unknown values to distinct outcomes with provenance.

**View contract.** The server takes dataset revision, mode, clock, cutoff, filters, event and selection. It returns one coherent snapshot for list, map, case, timeline, plot, images and evidence. Clocks include public and received, with archive reconstruction as an explicitly inferred policy. Modes are strict or reconstruction, with synthetic strict runs distinctly labelled. Freeze rules and source membership per dataset revision. Use opaque revision handles, never counts or hashes of future content in labels. Resolve selections only against eligible data. Hidden and absent IDs give the same response. Ignore superseded browser requests and replace all panels together.

## ADR-004 · Append-only evidence and reversible decisions

A uses immutable in-memory inputs. B uses [SQLite](https://www.sqlite.org/whentouse.html), one local writer and immutable files addressed by SHA-256. The Rust `app::Repository` port is implemented by `SqliteStore` using [rusqlite](https://github.com/rusqlite/rusqlite) 0.44.0 with bundled SQLite. Enable foreign keys on every connection, use strict tables, bound statements and short transactions.

ISSUE-0010 provides two checked migrations, local evidence files and bounded frozen evaluation. A published run describes the complete revision. Earlier received-time cutoffs are read from that revision and re-evaluated. DB1 exercises real process interruptions and recovery, including migration, but does not simulate power loss. The offline backup and restore procedure is described in [Recovery](recovery.md). The integrated operational drill remains in ISSUE-0020.

[PostgreSQL](https://www.postgresql.org/docs/current/mvcc-intro.html) offers concurrent transactions and row-level controls at the cost of a server, credentials and separate administration. Revisit for multiple independent writers or sustained lock contention. For B, bounded local scans after time and key filtering suffice. Measure before adding a spatial extension, search service, worker, broker or cache server. Consuming a future stream only requires a source adapter and durable progress.

### M1 · Logical records

These are persistence requirements. Embed small values with their owners and use foreign-key joins for shared evidence.

| Record | Cardinality, identity and history |
| --- | --- |
| Receipt | One fetch or file read has provider, request scope, fetch time, status, supplied version metadata, raw digest, retention rights and permitted bytes or a restricted reference. A receipt may contain many records. Repeated receipts may support the same record. Keep source pointers. |
| Document | Unique by provider, namespace and exact document ID. One document has many immutable versions with publication, edit and availability evidence. Each version has zero or more claims, each anchored to that version, passage, extraction rule and polarity or interpretation. |
| Observation | A claim may describe several observations or none. Many claims may cite one observation. Preserve instrument, interval, band, method, value, uncertainty or upper limit. Each value carries original representation, normalized value where known and conversion provenance. A scoped detection ID identifies a measurement across searches. Preserve conflicting variants. |
| Position and image | Attach zero or more localizations to evidence with frame, epoch, centre or region, error model and confidence. Tie each image revision to exact exposure or documented reference/context, kind, metadata and receipt. Identical bytes can have different associations. |
| Event and object | Separate stable internal IDs. A long-lived source can have many outbursts. An event can have several proposed sources. An external name carries provider, namespace, scope, exact spelling, validity and evidence for each typed relationship. Discussion labels alone confer no physical identity. |
| Run and edge | A run records the precise eligible input versions, search origins, extractor and rule versions, parameters, dataset, clock, mode and cutoff. Each directed edge revision has typed endpoints, relation, status, reasons, supporting and opposing evidence, validity and a run. Keep processing time separately. One run can assess many alternatives. |

Enforce endpoint existence, allowed endpoint kinds, ordered time bounds where known and uniqueness of each evidence link and of each directed relation per endpoint pair and run. Index receipt time by source, version availability by document and clock, claim anchors, scoped identifiers, observation time by object, image kind by detection, both edge directions by run and evidence links in reverse. Use indexed keys for retrieval, then the core for exact eligibility and spherical tests.

### M2 · Version and identity rules

1. Key a supplied version by document and exact version token. Keep a separate digest of the version payload excluding delivery wrappers. Equal deliveries add audit history only. Different payloads under the same key retain both variants and flag a conflict when both are eligible. Withhold a unique winner pending evidence. Enforce uniqueness per key and variant.
2. Without a version token, use a trustworthy revision timestamp scoped to the document. Otherwise retain distinct content as unordered variants, coalescing exact repeats only within that identity. Compare authoritative sequence numbers numerically without rounding. Never use arrival order to displace a newer version. A new report number is a separate document even when it corrects another.
3. Keep old event IDs resolvable. A split or merge creates new IDs and evidenced lineage edges effective from the decision. An old link opens its historical case and offers eligible successor links. A reversal appends a superseding decision. Rebuild grouping and ordering from eligible evidence, independent of insertion IDs.

## ADR-005 · Publish only complete revisions

1. Capture allowed input, validate the envelope and record the receipt with durable pending status in one database transaction. Stage permitted files in the target directory, flush, verify and atomically publish by digest before committing references. A verified existing file may be reused. Record rejected inputs with bounded diagnostics. If storage is forbidden, process transient bytes and flag any unrepeatable gap.
2. Decode and extract versioned claims. Commit accepted facts, quarantine reasons and pending evaluation together. Derive search requests from eligible positions and explicit mentions independently. Record request context and response coverage. Perform network work outside transactions. Responses re-enter through step 1.
3. Evaluate the eligible set for a fixed input revision in deterministic order. Initially recompute the bounded case set so retractions and lost links are covered. Atomically commit the run, edge revisions, completed work and published revision pointer. If the base changed, retry on the new base. Readers stay on the last complete revision during processing. Pending searches remain explicit.
4. On restart, inspect pending work and verify referenced files. Resume idempotently by input version, operation, rule and parameters. Missing or corrupt evidence becomes unavailable until restored or independently reacquired. A refetch has its own receipt. Reconcile unreferenced files with pending work before cleanup.

**Correction.** If a revised document moves the centre so a detection leaves its circle, keep the old bytes where permitted, claim, detection, search and run. Extract the new position, repeat the cone search and reassess both previous and new candidates. Record lost support and any withdrawal with its effective time. Reopening the earlier revision still explains the original candidate.

### Q1 · Open an event at a cutoff

Read the pinned revision in one snapshot. Select evidence eligible for its clock and cutoff before resolving versions, conflicts, identifiers, groups or search seeds. Reuse an exact matching run or evaluate those inputs with the pinned rules. Resolve the event, apply display filters and return only reachable eligible data. Check image and evidence requests against that same view before cache lookup. A missing historical revision yields an explicit unavailable view.

### Q2 · Explain one association

Start at the visible edge revision and its run. Follow each supporting and opposing link through the observation or claim to the exact source row or passage, document version and receipt. Return the allowed excerpt or reference, units, computed values, rule, parameters and limitations. Show repeated citations of the same original together. Keep operational receipt details outside replay when they would reveal later knowledge.

## ADR-006 · Operations and recovery

**Sizing assumptions.** For one user, 1,000 reports × 20 KiB plus 10,000 rows × 2 KiB total about 39 MiB. Three 200 KiB images for each of 100 selected detections add 59 MiB. Allow another 100 MiB for database history and indexes. Budget roughly 200 MiB per full snapshot and 600 MiB for three generations, plus working space. Measure growth after a representative import. Cap disposable previews and responses at 256 MiB with least-recently-used eviction. Never evict unique replay evidence as cache.

Fetch only selected scopes and images. Start with two outbound requests total, one per provider, subject to tighter provider limits. Log import ID, source, scope, timestamps, accepted, repeated, conflicted and rejected counts, reasons, gaps and missing image causes. Track last complete success separately from attempts. Show age and warn after a configurable interval, initially 24 hours for active sync. Label frozen fixtures separately.

**Input safety.** Bind only to loopback, validate Host, deny cross-origin access and keep reads free of import side effects. Require explicit local action for imports. For browser writes require same-origin POST and a per-session token. Construct [outbound requests](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html) from fixed HTTPS providers and typed parameters. Reject redirects and private or special network destinations at connection time. Set deadlines and [size limits](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) before and after decompression, initially 5 MiB per data response or input file and 10 MiB per image with a 16 megapixel decode cap. Reject unsupported formats and path traversal. Serve validated raster previews only. Render [plain text](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html) in ordinary text nodes and allow only validated source links. Keep credentials outside the repository, URLs, fixtures and logs. Redact headers and omit raw bodies from diagnostics.

**Restore drill.** Pause writes and eviction. Use the [SQLite backup API](https://www.sqlite.org/backup.html), copy referenced durable files and record hashes, schema, dataset and software revision. Verify before rotating off-device generations. Back up after imports and before upgrades. Apply numbered, checksummed SQL migrations transactionally with a schema ledger. Fail closed on drift or a newer schema. Test both a fresh database and an upgrade from the previous release.

Restore into an empty directory with the matching software. Verify hashes, SQLite integrity and foreign keys, replay a known cutoff, compare evidence and image digests, then repeat an import and check unchanged scientific results. Test interrupted migration and missing-file detection. Switch only after verification, preserving the previous store. Rebuild indexes, derived views and previews from retained inputs. Lost original versions, actual receipt times, unique image bytes and decisions without backups may be irrecoverable.
