-- The reasons are listed in `SkipReason` alone, so that a new one needs no migration.
CREATE TABLE skipped_kind_new (
    folder_id INTEGER NOT NULL REFERENCES folder ON DELETE CASCADE,
    extension TEXT NOT NULL,
    reason    TEXT NOT NULL,
    files     INTEGER NOT NULL,
    PRIMARY KEY (folder_id, extension, reason)
) STRICT, WITHOUT ROWID;
INSERT INTO skipped_kind_new SELECT * FROM skipped_kind;
DROP TABLE skipped_kind;
ALTER TABLE skipped_kind_new RENAME TO skipped_kind;
