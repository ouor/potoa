-- Settings of tags can be undone too. The kinds are listed in `ChangeKind` alone. A step
-- from before is not worth moving.
DROP TABLE change_item;
DROP TABLE change_batch;

CREATE TABLE change_batch (
    id        INTEGER PRIMARY KEY,
    kind      TEXT NOT NULL,
    count     INTEGER NOT NULL,          -- photos, faces, groups or tags that changed
    at        INTEGER NOT NULL,
    undone_at INTEGER
) STRICT;

CREATE TABLE change_item (
    batch_id INTEGER NOT NULL REFERENCES change_batch ON DELETE CASCADE,
    seq      INTEGER NOT NULL,
    before   TEXT NOT NULL,             -- JSON, typed in potoa-store
    PRIMARY KEY (batch_id, seq)
) STRICT, WITHOUT ROWID;
