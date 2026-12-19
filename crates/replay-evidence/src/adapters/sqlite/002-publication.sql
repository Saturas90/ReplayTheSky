-- This dataset has one fixed profile and received clock. A shared version
-- keeps its publication separately from each capture and its availability.
CREATE TABLE documents (
    document INTEGER PRIMARY KEY,
    provider TEXT NOT NULL,
    namespace TEXT NOT NULL,
    external_id TEXT NOT NULL,
    UNIQUE (provider, namespace, external_id)
) STRICT;

CREATE TABLE versions (
    version INTEGER PRIMARY KEY,
    document INTEGER NOT NULL REFERENCES documents,
    identity_kind TEXT NOT NULL CHECK (identity_kind IN ('token', 'edit', 'unordered')),
    identity TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL,
    published_at TEXT,
    edited_at TEXT,
    CHECK (published_at IS NULL OR edited_at IS NULL OR published_at <= edited_at),
    UNIQUE (document, identity_kind, identity, payload_sha256),
    UNIQUE (document, version)
) STRICT;

CREATE INDEX publication_time ON versions(document, published_at);
CREATE INDEX edits ON versions(document, edited_at);

CREATE TABLE deliveries (
    operation TEXT PRIMARY KEY REFERENCES receipts,
    document INTEGER NOT NULL,
    version INTEGER NOT NULL,
    received_at TEXT NOT NULL,
    FOREIGN KEY (document, version) REFERENCES versions(document, version)
) STRICT;

CREATE INDEX availability ON deliveries(document, received_at, version);
CREATE INDEX version_receipts ON deliveries(version);

CREATE TABLE events (
    event INTEGER PRIMARY KEY,
    discussion_key TEXT UNIQUE NOT NULL
) STRICT;

CREATE TABLE claims (
    version INTEGER NOT NULL REFERENCES versions,
    pointer TEXT NOT NULL,
    interpretation TEXT NOT NULL,
    event INTEGER REFERENCES events,
    detail TEXT NOT NULL,
    PRIMARY KEY (version, pointer, interpretation)
) STRICT;

CREATE INDEX event_claims ON claims(event, version);

CREATE TABLE contexts (
    operation TEXT PRIMARY KEY REFERENCES receipts,
    detail TEXT NOT NULL
) STRICT;

CREATE TABLE objects (
    object INTEGER PRIMARY KEY,
    provider TEXT NOT NULL,
    external_id TEXT NOT NULL,
    UNIQUE (provider, external_id)
) STRICT;

CREATE TABLE detections (
    detection INTEGER PRIMARY KEY,
    object INTEGER NOT NULL REFERENCES objects,
    candid TEXT NOT NULL,
    UNIQUE (object, candid)
) STRICT;

CREATE INDEX detection_identity ON detections(candid, object);

-- Each occurrence is linked to its exact source, including conflicting values.
CREATE TABLE observations (
    operation TEXT NOT NULL REFERENCES receipts,
    pointer TEXT NOT NULL,
    detection INTEGER NOT NULL REFERENCES detections,
    observed_at TEXT NOT NULL,
    detail TEXT NOT NULL,
    PRIMARY KEY (operation, pointer)
) STRICT;

CREATE INDEX measurements ON observations(detection, observed_at);

CREATE TABLE revisions (
    handle TEXT PRIMARY KEY,
    base TEXT REFERENCES revisions,
    cutoff TEXT NOT NULL,
    processed_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    evaluation TEXT NOT NULL
) STRICT;

CREATE TABLE members (
    revision TEXT NOT NULL REFERENCES revisions,
    operation TEXT NOT NULL REFERENCES receipts,
    PRIMARY KEY (revision, operation)
) STRICT;

CREATE INDEX memberships ON members(operation, revision);

-- Endpoint types are fixed by their foreign keys. A candidate is a directed
-- detection -> event edge. Constrain both endpoints to this exact run.
CREATE TABLE run_events (
    revision TEXT NOT NULL REFERENCES revisions,
    event INTEGER NOT NULL REFERENCES events,
    PRIMARY KEY (revision, event)
) STRICT;

CREATE TABLE run_detections (
    revision TEXT NOT NULL REFERENCES revisions,
    detection INTEGER NOT NULL REFERENCES detections,
    PRIMARY KEY (revision, detection)
) STRICT;

CREATE TABLE candidates (
    revision TEXT NOT NULL,
    detection INTEGER NOT NULL,
    event INTEGER NOT NULL,
    assessment TEXT NOT NULL,
    detail TEXT NOT NULL,
    PRIMARY KEY (revision, detection, event),
    FOREIGN KEY (revision, detection) REFERENCES run_detections,
    FOREIGN KEY (revision, event) REFERENCES run_events
) STRICT;

CREATE INDEX event_candidates ON candidates(revision, event, detection);

CREATE TABLE evidence (
    revision TEXT NOT NULL,
    detection INTEGER NOT NULL,
    event INTEGER NOT NULL,
    operation TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN
        ('Position', 'Cone', 'Measurement', 'Report', 'Trigger', 'Opposition')),
    PRIMARY KEY (revision, detection, event, operation, role),
    FOREIGN KEY (revision, detection, event) REFERENCES candidates,
    FOREIGN KEY (revision, operation) REFERENCES members
) STRICT;

CREATE INDEX evidence_links ON evidence(operation, revision, detection, event);

CREATE TABLE publication (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    revision TEXT NOT NULL REFERENCES revisions
) STRICT;
