-- Documents are stored as JSON that the domain types validate when they are read back.
CREATE TABLE reviews (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    repository_path TEXT NOT NULL,
    target_ref TEXT NOT NULL,
    head_ref TEXT NOT NULL,
    status TEXT NOT NULL,
    snapshot_id INTEGER NOT NULL REFERENCES snapshots (id) DEFERRABLE INITIALLY DEFERRED,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE snapshots (
    id INTEGER PRIMARY KEY,
    review_id TEXT NOT NULL REFERENCES reviews (id) DEFERRABLE INITIALLY DEFERRED,
    document TEXT NOT NULL
) STRICT;

CREATE TABLE runs (
    id TEXT PRIMARY KEY,
    review_id TEXT NOT NULL REFERENCES reviews (id),
    snapshot_id INTEGER NOT NULL REFERENCES snapshots (id),
    position INTEGER NOT NULL,
    document TEXT NOT NULL,
    UNIQUE (review_id, position)
) STRICT;

CREATE TABLE evidence (
    run_id TEXT NOT NULL REFERENCES runs (id),
    id TEXT NOT NULL,
    document TEXT NOT NULL,
    PRIMARY KEY (run_id, id)
) STRICT;

CREATE TABLE findings (
    run_id TEXT NOT NULL REFERENCES runs (id),
    id TEXT NOT NULL,
    document TEXT NOT NULL,
    PRIMARY KEY (run_id, id)
) STRICT;

CREATE TABLE surfaces (
    run_id TEXT NOT NULL REFERENCES runs (id),
    id TEXT NOT NULL,
    document TEXT NOT NULL,
    PRIMARY KEY (run_id, id)
) STRICT;

CREATE TABLE decisions (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    review_id TEXT NOT NULL REFERENCES reviews (id),
    document TEXT NOT NULL
) STRICT;

CREATE TABLE audit_events (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    review_id TEXT NOT NULL REFERENCES reviews (id),
    recorded_at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    -- An identifier or a count, never source text, a path or a title.
    subject TEXT
) STRICT;

CREATE INDEX snapshots_by_review ON snapshots (review_id);
CREATE INDEX decisions_by_review ON decisions (review_id);
CREATE INDEX audit_events_by_review ON audit_events (review_id);

-- The history is append-only. Deleting a whole review names it here first, in one transaction.
CREATE TABLE erasures (review_id TEXT PRIMARY KEY) STRICT;

CREATE TRIGGER snapshots_keep BEFORE UPDATE ON snapshots
BEGIN SELECT RAISE (ABORT, 'snapshots are append-only'); END;
CREATE TRIGGER evidence_keep BEFORE UPDATE ON evidence
BEGIN SELECT RAISE (ABORT, 'evidence is append-only'); END;
CREATE TRIGGER findings_keep BEFORE UPDATE ON findings
BEGIN SELECT RAISE (ABORT, 'findings are append-only'); END;
CREATE TRIGGER surfaces_keep BEFORE UPDATE ON surfaces
BEGIN SELECT RAISE (ABORT, 'surfaces are append-only'); END;
CREATE TRIGGER decisions_keep BEFORE UPDATE ON decisions
BEGIN SELECT RAISE (ABORT, 'decisions are append-only'); END;
CREATE TRIGGER audit_events_keep BEFORE UPDATE ON audit_events
BEGIN SELECT RAISE (ABORT, 'audit events are append-only'); END;

CREATE TRIGGER snapshots_stay BEFORE DELETE ON snapshots
WHEN NOT EXISTS (SELECT 1 FROM erasures WHERE review_id = OLD.review_id)
BEGIN SELECT RAISE (ABORT, 'snapshots are append-only'); END;
CREATE TRIGGER evidence_stays BEFORE DELETE ON evidence
WHEN NOT EXISTS (SELECT 1 FROM erasures JOIN runs USING (review_id) WHERE runs.id = OLD.run_id)
BEGIN SELECT RAISE (ABORT, 'evidence is append-only'); END;
CREATE TRIGGER findings_stay BEFORE DELETE ON findings
WHEN NOT EXISTS (SELECT 1 FROM erasures JOIN runs USING (review_id) WHERE runs.id = OLD.run_id)
BEGIN SELECT RAISE (ABORT, 'findings are append-only'); END;
CREATE TRIGGER surfaces_stay BEFORE DELETE ON surfaces
WHEN NOT EXISTS (SELECT 1 FROM erasures JOIN runs USING (review_id) WHERE runs.id = OLD.run_id)
BEGIN SELECT RAISE (ABORT, 'surfaces are append-only'); END;
CREATE TRIGGER decisions_stay BEFORE DELETE ON decisions
WHEN NOT EXISTS (SELECT 1 FROM erasures WHERE review_id = OLD.review_id)
BEGIN SELECT RAISE (ABORT, 'decisions are append-only'); END;
CREATE TRIGGER audit_events_stay BEFORE DELETE ON audit_events
WHEN NOT EXISTS (SELECT 1 FROM erasures WHERE review_id = OLD.review_id)
BEGIN SELECT RAISE (ABORT, 'audit events are append-only'); END;
