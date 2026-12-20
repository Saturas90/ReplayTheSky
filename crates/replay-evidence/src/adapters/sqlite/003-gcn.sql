-- Remote operations are outside replay membership. Keep their bounded
-- checkpoint separate from the history of completed and interrupted runs.
CREATE TABLE gcn_checkpoint (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    data BLOB NOT NULL CHECK (length(data)<=4194304),
    sha256 TEXT NOT NULL
) STRICT;

CREATE TABLE gcn_runs (
    id TEXT PRIMARY KEY,
    data BLOB NOT NULL CHECK (length(data)<=131072),
    revision TEXT REFERENCES revisions
) STRICT;

CREATE TABLE gcn_attempts (
    serial INTEGER PRIMARY KEY,
    run TEXT NOT NULL REFERENCES gcn_runs,
    scope TEXT NOT NULL,
    data BLOB NOT NULL CHECK (length(data)<=16384),
    sha256 TEXT NOT NULL,
    receipt TEXT REFERENCES receipts
) STRICT;
CREATE INDEX gcn_requests ON gcn_attempts(scope,serial);
