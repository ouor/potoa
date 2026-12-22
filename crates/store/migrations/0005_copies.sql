-- The kinds of jobs are listed in `JobKind` alone, so that a new one needs no migration.
CREATE TABLE job_new (
    id         INTEGER PRIMARY KEY,
    kind       TEXT NOT NULL,
    status     TEXT NOT NULL CHECK (status IN ('queued', 'running', 'paused', 'interrupted', 'done', 'failed', 'cancelled')),
    pause_code TEXT,                    -- ErrorCode when the app paused by itself
    scope      TEXT NOT NULL,           -- JSON, typed in potoa-engine
    total      INTEGER,                 -- what was left at the start: progress counts from here
    created_at INTEGER NOT NULL,
    ended_at   INTEGER
) STRICT;
INSERT INTO job_new (id, kind, status, pause_code, scope, total, created_at, ended_at)
    SELECT id, kind, status, pause_code, scope, total, created_at, ended_at FROM job;
DROP TABLE job;
ALTER TABLE job_new RENAME TO job;
CREATE INDEX job_open ON job (status) WHERE ended_at IS NULL;

-- Copying photos out (PRD OUT). Originals are only read.
CREATE TABLE copy_run (
    id         INTEGER PRIMARY KEY,
    folder     TEXT NOT NULL,           -- made by the app for this run
    -- Random and part of the names of unfinished copies: such a file is the app's.
    mark       TEXT NOT NULL,
    started_at INTEGER NOT NULL
) STRICT;

CREATE TABLE copy_item (
    run_id   INTEGER NOT NULL REFERENCES copy_run ON DELETE CASCADE,
    photo_id INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    -- 'copying' is written before anything is made in the folder. After a crash the names
    -- and hashes in `made` tell which files there are the app's.
    step     TEXT NOT NULL CHECK (step IN ('planned', 'copying', 'copied', 'failed')),
    made     TEXT,                      -- JSON: names and SHA-256
    file_id  INTEGER REFERENCES photo_file,  -- the one with the problem
    code     TEXT,                      -- ErrorCode
    PRIMARY KEY (run_id, photo_id)
) STRICT, WITHOUT ROWID;
