-- One local bookmark for the report dataset. No row until acknowledgement.
CREATE TABLE report_visit (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    revision TEXT NOT NULL REFERENCES revisions,
    membership_sha256 TEXT NOT NULL CHECK (length(membership_sha256) = 64)
) STRICT;

-- A report publication coalesces retries. Keep one independent witness
-- per receipt so an earlier cutoff can verify even the first delivery
-- without consulting the complete evaluation or a later visit.
CREATE TABLE report_origins (
    operation TEXT PRIMARY KEY REFERENCES receipts,
    origin TEXT NOT NULL REFERENCES revisions,
    received_at TEXT NOT NULL,
    request TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL
) STRICT;

CREATE INDEX report_origin_revision ON report_origins(origin, received_at);

-- An old evaluation preserves report order and the representative receipts.
-- Record the first discrepancy per pin without inferring an operation.
CREATE TABLE report_gaps (
    revision TEXT PRIMARY KEY REFERENCES revisions,
    unavailable_from TEXT NOT NULL
) STRICT;

-- Reproduce select and replay_with for one bounded publication at a time.
-- Keep the first delivery per document payload, then number the reports
-- in receipt order. Equal timestamps still have distinct evidence indices.
WITH checked AS MATERIALIZED (
    SELECT p.handle, (
        WITH ranked AS (
            SELECT r.received_at, r.request, r.sha256, r.operation, v.payload_sha256,
                   row_number() OVER (
                       PARTITION BY v.document, v.payload_sha256
                       ORDER BY r.received_at, r.request, r.sha256, r.operation
                   ) AS delivery
            FROM members m JOIN receipts r USING(operation)
            JOIN deliveries d USING(operation) JOIN versions v USING(version)
            WHERE m.revision=p.handle
        ), sequences(ordinal, received_at, sha256, payload) AS (
            -- Pad the serialized UTC fraction to the receipt clock's nine digits.
            SELECT key, substr(at,1,19) || '.' ||
                        substr(rtrim(substr(at,21),'Z') || '000000000',1,9) || 'Z',
                   sha256, payload
            FROM (
                SELECT key, value ->> 'receivedAt' AS at, value ->> 'sha256' AS sha256,
                       value ->> 'payloadSha256' AS payload
                FROM json_each(p.evaluation, '$.reports')
                WHERE type='object'
            )
            UNION ALL
            SELECT row_number() OVER (ORDER BY received_at, request, sha256, operation) - 1,
                   received_at, sha256, payload_sha256
            FROM ranked WHERE delivery=1
        )
        -- Each sequence has unique ordinals. A matching row occurs twice.
        SELECT min(received_at) FROM (
            SELECT received_at FROM sequences
            GROUP BY ordinal, received_at, sha256, payload HAVING count(*)<>2
        )
    ) AS unavailable_from
    FROM revisions p
    WHERE (SELECT rule FROM profile WHERE singleton=1)='report-only-1'
      AND CASE WHEN json_valid(p.evaluation) THEN json_type(p.evaluation,'$.reports') END='array'
)
INSERT INTO report_gaps SELECT * FROM checked WHERE unavailable_from IS NOT NULL;

-- The saved cutoff also rules out late retries omitted from the report list.
INSERT INTO report_gaps
SELECT m.revision, min(r.received_at)
FROM members m JOIN receipts r USING(operation) JOIN revisions p ON p.handle=m.revision
WHERE (SELECT rule FROM profile WHERE singleton=1)='report-only-1'
AND r.received_at>p.cutoff
GROUP BY m.revision
ON CONFLICT(revision) DO UPDATE SET unavailable_from=min(unavailable_from, excluded.unavailable_from);

-- An extra member in a damaged prefix cannot establish an origin that
-- would make an intact intervening publication appear incomplete.
WITH RECURSIVE chain(handle, depth) AS (
    SELECT handle, 0 FROM revisions WHERE base IS NULL
    UNION ALL SELECT r.handle, c.depth+1 FROM revisions r JOIN chain c ON r.base=c.handle
), usable AS NOT MATERIALIZED (
    SELECT m.revision, m.operation, r.request, r.sha256
    FROM members m JOIN receipts r USING(operation)
    WHERE NOT EXISTS (SELECT 1 FROM report_gaps
                      WHERE revision=m.revision AND unavailable_from<=r.received_at)
)
INSERT INTO report_origins
SELECT m.operation, m.revision, d.received_at, m.request, m.sha256, v.payload_sha256
FROM usable m JOIN revisions p ON p.handle=m.revision JOIN chain c ON c.handle=m.revision
JOIN deliveries d USING(operation) JOIN versions v USING(version)
WHERE (SELECT rule FROM profile WHERE singleton=1)='report-only-1'
AND NOT EXISTS (SELECT 1 FROM usable prior
                WHERE prior.revision=p.base AND prior.operation=m.operation)
ORDER BY c.depth
ON CONFLICT(operation) DO NOTHING;

CREATE TRIGGER record_report_origin AFTER INSERT ON members
WHEN (SELECT rule FROM profile WHERE singleton=1)='report-only-1'
AND NOT EXISTS (SELECT 1 FROM report_origins WHERE operation=NEW.operation)
BEGIN
    INSERT INTO report_origins
    SELECT r.operation, NEW.revision, d.received_at, r.request, r.sha256, v.payload_sha256
    FROM receipts r JOIN deliveries d USING(operation) JOIN versions v USING(version)
    WHERE r.operation=NEW.operation;
END;
