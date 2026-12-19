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

-- A staging row is an intent, never a promise that a file is available.
CREATE TABLE receipts (
    operation TEXT PRIMARY KEY,
    provider TEXT NOT NULL CHECK (provider IN ('GCN', 'Fink')),
    request TEXT NOT NULL,
    received_at TEXT NOT NULL,
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64 AND sha256 NOT GLOB '*[^0-9a-f]*'),
    retention TEXT NOT NULL CHECK (retention IN ('local', 'reference')),
    state TEXT NOT NULL CHECK (state IN
        ('staging', 'captured', 'ready', 'published', 'rejected', 'restricted')),
    rejection TEXT,
    CHECK ((state = 'rejected') = (rejection IS NOT NULL)),
    CHECK ((retention = 'local' AND state <> 'restricted')
         OR (retention = 'reference' AND state IN ('restricted', 'rejected')))
) STRICT;

CREATE INDEX source_time ON receipts(provider, received_at);
CREATE INDEX work_queue ON receipts(state, received_at);
