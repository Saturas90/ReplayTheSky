CREATE TABLE migrations (
    version INTEGER PRIMARY KEY,
    sha256 TEXT NOT NULL
) STRICT;

CREATE TABLE profile (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    extractor TEXT NOT NULL,
    rule TEXT NOT NULL,
    parameters TEXT NOT NULL,
    mode TEXT NOT NULL
) STRICT;

-- The first event pins the report revision and opens an empty refresh.
-- Every later event is one physical attempt, including failures.
CREATE TABLE events (
    position INTEGER PRIMARY KEY,
    handle TEXT UNIQUE NOT NULL CHECK (length(handle) = 32),
    refresh TEXT NOT NULL REFERENCES events(handle),
    parent TEXT UNIQUE REFERENCES events(handle),
    revision TEXT NOT NULL,
    report TEXT NOT NULL CHECK (length(report) = 64),
    scope TEXT NOT NULL,
    synthetic INTEGER NOT NULL CHECK (synthetic IN (0,1)),
    received_at TEXT NOT NULL,
    query TEXT,
    retry_at TEXT,
    capture TEXT,
    seal TEXT NOT NULL CHECK (length(seal) = 64),
    CHECK ((parent IS NULL) = (handle = refresh)),
    CHECK ((parent IS NULL) = (query IS NULL)),
    CHECK ((parent IS NULL) = (capture IS NULL))
) STRICT;

CREATE INDEX scope ON events(revision, report, synthetic, position);
CREATE INDEX journal ON events(refresh, position);
CREATE INDEX request ON events(revision, report, synthetic, query, position);
CREATE INDEX cooldown ON events(synthetic, retry_at, received_at) WHERE parent IS NOT NULL;
CREATE INDEX refreshed ON events(revision, report, synthetic, received_at);

-- An event without a publication is a durable pending capture. The commit
-- below publishes the attempt and its exact detection index together.
-- A recovered capture can be published after a more recent refresh.
CREATE TABLE publications (
    serial INTEGER PRIMARY KEY,
    handle TEXT UNIQUE NOT NULL REFERENCES events(handle),
    complete INTEGER NOT NULL CHECK (complete IN (0,1)),
    outcome TEXT NOT NULL,
    witnesses TEXT NOT NULL,
    last_success TEXT,
    assessment_limited INTEGER NOT NULL CHECK (assessment_limited IN (0,1)),
    seal TEXT NOT NULL CHECK (length(seal) = 64)
) STRICT;

CREATE TABLE heads (
    revision TEXT NOT NULL,
    report TEXT NOT NULL,
    synthetic INTEGER NOT NULL CHECK (synthetic IN (0,1)),
    handle TEXT NOT NULL REFERENCES publications(handle),
    PRIMARY KEY (revision,report,synthetic)
) STRICT;

CREATE TABLE detections (
    handle TEXT NOT NULL REFERENCES publications(handle),
    row_number INTEGER NOT NULL CHECK (row_number >= 0),
    object_id TEXT NOT NULL,
    candid TEXT NOT NULL CHECK (length(candid) BETWEEN 1 AND 128 AND candid NOT GLOB '*[^0-9]*'),
    PRIMARY KEY (handle, row_number)
) STRICT;

CREATE INDEX by_candid ON detections(candid, handle);

-- A small lookup index for future publications. A later receipt of the
-- same scientific variant need not be decoded or checked on another read.
-- Immutable publications name their actual witnesses independently.
CREATE TABLE variants (
    synthetic INTEGER NOT NULL CHECK (synthetic IN (0,1)),
    candid TEXT NOT NULL,
    science TEXT NOT NULL CHECK (length(science)=64),
    received_at TEXT NOT NULL,
    handle TEXT NOT NULL,
    row_number INTEGER NOT NULL,
    FOREIGN KEY(handle,row_number) REFERENCES detections(handle,row_number),
    PRIMARY KEY (synthetic,candid,science)
) STRICT;

CREATE INDEX by_time ON variants(synthetic,candid,received_at,science);

-- Check the whole set for a key before applying cutoff and scope filters.
-- Its seal survives removal or reassignment of the last index row.
CREATE TABLE variant_sets (
    synthetic INTEGER NOT NULL CHECK (synthetic IN (0,1)),
    candid TEXT NOT NULL,
    seal TEXT NOT NULL CHECK (length(seal)=64),
    PRIMARY KEY (synthetic,candid)
) STRICT;
