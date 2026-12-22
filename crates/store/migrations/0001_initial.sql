-- Conventions
--   * Ids are INTEGER PRIMARY KEY and fit in u32.
--   * Moments (created_at ...) are UTC milliseconds. Calendar dates (date_*) are local
--     seconds since 1970-01-01 without a time zone, as half-open ranges [start, end).
--   * What a person decided, what a model said and what is derived from both live in
--     separate tables. Tables marked DERIVED can be rebuilt from the others.

CREATE TABLE setting (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL            -- JSON
) STRICT;

-- Library ------------------------------------------------------------------

CREATE TABLE folder (
    id         INTEGER PRIMARY KEY,
    path       TEXT NOT NULL,
    path_key   TEXT NOT NULL UNIQUE,   -- case-folded, for comparing
    active     INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),   -- 0: removed, data kept
    connected  INTEGER NOT NULL DEFAULT 1 CHECK (connected IN (0, 1)),
    scanned_at INTEGER
) STRICT;

CREATE TABLE skipped_kind (
    folder_id INTEGER NOT NULL REFERENCES folder ON DELETE CASCADE,
    extension TEXT NOT NULL,
    reason    TEXT NOT NULL CHECK (reason IN ('unsupported', 'cloud_only')),
    files     INTEGER NOT NULL,
    PRIMARY KEY (folder_id, extension, reason)
) STRICT, WITHOUT ROWID;

CREATE TABLE place (
    id           INTEGER PRIMARY KEY,
    parent_id    INTEGER REFERENCES place,
    level        TEXT NOT NULL CHECK (level IN ('country', 'region', 'city')),
    name         TEXT NOT NULL,
    country_code TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX place_name ON place (country_code, level, name, ifnull(parent_id, 0));

CREATE TABLE photo (
    id          INTEGER PRIMARY KEY,
    fingerprint TEXT NOT NULL UNIQUE,  -- 'format:width:height:algorithm:hash'
    format      TEXT NOT NULL CHECK (format IN ('jpeg', 'heic', 'png', 'webp', 'raw')),
    width       INTEGER NOT NULL,
    height      INTEGER NOT NULL,
    latitude    REAL,
    longitude   REAL,
    country_id  INTEGER REFERENCES place,
    region_id   INTEGER REFERENCES place,
    city_id     INTEGER REFERENCES place,

    -- Chosen from the evidence of the photo's files. DERIVED.
    auto_date_start     INTEGER,
    auto_date_end       INTEGER,
    auto_date_precision INTEGER CHECK (auto_date_precision BETWEEN 1 AND 4),  -- year, month, day, time
    auto_date_source    TEXT CHECK (auto_date_source IN ('capture', 'file_name', 'post')),
    -- Set by a person. Never written to files, never touched by scans.
    human_date_start     INTEGER,
    human_date_end       INTEGER,
    human_date_precision INTEGER CHECK (human_date_precision BETWEEN 1 AND 3),

    date_start INTEGER GENERATED ALWAYS AS (ifnull(human_date_start, auto_date_start)) STORED,
    date_end   INTEGER GENERATED ALWAYS AS (ifnull(human_date_end, auto_date_end)) STORED,
    date_precision INTEGER GENERATED ALWAYS AS (ifnull(human_date_precision, auto_date_precision)) STORED,
    date_source TEXT GENERATED ALWAYS AS
        (CASE WHEN human_date_start IS NULL THEN auto_date_source ELSE 'human' END) STORED,

    -- From the photo's files and folders. DERIVED.
    visible  INTEGER NOT NULL DEFAULT 1 CHECK (visible IN (0, 1)),
    -- The main file: the first by folder, then name. Photos without a date are shown in
    -- this order, under this folder.
    main_folder_key TEXT NOT NULL,
    main_name_key   TEXT NOT NULL,
    ratio           REAL NOT NULL CHECK (ratio > 0),   -- width / height as shown, upright

    created_at INTEGER NOT NULL,
    CHECK ((auto_date_start IS NULL) = (auto_date_source IS NULL)),
    CHECK ((human_date_start IS NULL) = (human_date_precision IS NULL))
) STRICT;
-- The one display order: newest first; inside a year, months before "month unknown";
-- photos without a date last, by folder and name.
CREATE INDEX photo_order ON photo (visible, date_start DESC, date_precision DESC,
                                main_folder_key, main_name_key, id);

CREATE TABLE photo_file (
    id          INTEGER PRIMARY KEY,
    photo_id    INTEGER NOT NULL REFERENCES photo,
    folder_id   INTEGER NOT NULL REFERENCES folder,
    path        TEXT NOT NULL,
    path_key    TEXT NOT NULL UNIQUE,
    -- Same size and time: the content is not read again.
    size        INTEGER NOT NULL,
    modified_ns INTEGER NOT NULL,
    status      TEXT NOT NULL CHECK (status IN ('present', 'missing', 'unreadable')),
    orientation INTEGER NOT NULL DEFAULT 1 CHECK (orientation BETWEEN 1 AND 8),
    captured_start     INTEGER,
    captured_precision INTEGER CHECK (captured_precision BETWEEN 1 AND 4),
    -- Keywords and description found in the file, as JSON. Shown, not searched.
    fields      TEXT NOT NULL,

    -- What the name said. `parsed_name` is the name that gave the facts below: a rename
    -- to a meaningless name keeps the old one. A newer rules version parses it again.
    parsed_name   TEXT NOT NULL,
    rules_version INTEGER NOT NULL,
    origin        TEXT NOT NULL CHECK (origin IN ('x', 'kakao_talk', 'camera', 'unknown')),
    account       TEXT,
    post_id       TEXT,
    name_date_start     INTEGER,
    name_date_precision INTEGER CHECK (name_date_precision BETWEEN 1 AND 4),
    name_date_source    TEXT CHECK (name_date_source IN ('file_name', 'post'))
) STRICT;
CREATE INDEX photo_file_photo ON photo_file (photo_id);
CREATE INDEX photo_file_folder ON photo_file (folder_id);
CREATE INDEX photo_file_account ON photo_file (account, photo_id) WHERE account IS NOT NULL;
CREATE INDEX photo_file_rules ON photo_file (rules_version);

CREATE TABLE file_problem (
    path_key TEXT NOT NULL,
    stage    TEXT NOT NULL CHECK (stage IN ('read', 'decode', 'analyze', 'faces')),
    path     TEXT NOT NULL,
    photo_id INTEGER REFERENCES photo ON DELETE CASCADE,
    code     TEXT NOT NULL,          -- ErrorCode
    size     INTEGER NOT NULL,       -- retried only when size or time changes, or on request
    modified_ns INTEGER NOT NULL,
    at       INTEGER NOT NULL,
    PRIMARY KEY (path_key, stage)
) STRICT, WITHOUT ROWID;

-- An edited file whose old decisions could not be moved without asking (EX-12).
CREATE TABLE edit_question (
    old_photo_id INTEGER NOT NULL REFERENCES photo,
    new_photo_id INTEGER NOT NULL REFERENCES photo,
    answer       TEXT CHECK (answer IN ('same', 'different', 'unknown')),   -- NULL: not asked yet
    PRIMARY KEY (old_photo_id, new_photo_id)
) STRICT, WITHOUT ROWID;

-- Tags ---------------------------------------------------------------------

CREATE TABLE tag (
    id          INTEGER PRIMARY KEY,
    builtin_key TEXT UNIQUE,           -- NULL: made by the user
    name        TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('yes_no', 'choice')),
    scope       TEXT NOT NULL CHECK (scope IN ('everything', 'ordinary_photos')),
    -- draft: only trial photos may have results (TAG-6). Deleted tags leave no row: the
    -- words the app wrote into files are in written_keyword.
    status      TEXT NOT NULL CHECK (status IN ('draft', 'active')),
    enabled     INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    strictness  TEXT NOT NULL CHECK (strictness IN ('strict', 'normal', 'loose')),
    position    INTEGER NOT NULL,
    current_revision_id INTEGER REFERENCES tag_revision DEFERRABLE INITIALLY DEFERRED
) STRICT;
CREATE UNIQUE INDEX tag_name ON tag (name);

CREATE TABLE tag_value (
    id       INTEGER PRIMARY KEY,
    tag_id   INTEGER NOT NULL REFERENCES tag ON DELETE CASCADE,
    key      TEXT NOT NULL,             -- sent to the model
    label    TEXT NOT NULL,
    role     TEXT NOT NULL CHECK (role IN ('normal', 'yes', 'no', 'none', 'unknown')),
    keyword  TEXT,                      -- written to files; NULL: never written
    position INTEGER NOT NULL,
    UNIQUE (tag_id, key)
) STRICT;

-- Immutable: editing a question adds a row, and going back to an earlier text selects its
-- old row, whose answers are still there.
CREATE TABLE tag_revision (
    id         INTEGER PRIMARY KEY,
    tag_id     INTEGER NOT NULL REFERENCES tag ON DELETE CASCADE,
    question   TEXT NOT NULL,
    criteria   TEXT NOT NULL,           -- JSON: value key to criterion
    -- 1: the built-in text, asked together with the other eight. Always whole library.
    builtin    INTEGER NOT NULL DEFAULT 0 CHECK (builtin IN (0, 1)),
    -- 1: applied to everything, so new photos get it too (TAG-11). A one-time set of
    -- photos is a job with a fixed list instead.
    whole_library INTEGER NOT NULL DEFAULT 0 CHECK (whole_library IN (0, 1)),
    created_at INTEGER NOT NULL,
    CHECK (builtin <= whole_library)
) STRICT;
CREATE INDEX tag_revision_tag ON tag_revision (tag_id);

-- Everything besides the question that can change an answer.
CREATE TABLE analysis_setup (
    id             INTEGER PRIMARY KEY,
    purpose        TEXT NOT NULL CHECK (purpose IN ('tags', 'faces')),
    model          TEXT NOT NULL,       -- asset ids with their SHA-256
    runtime        TEXT NOT NULL,       -- 'llama.cpp b13590 vulkan'
    image_side     INTEGER NOT NULL,
    prompt_version INTEGER NOT NULL,
    -- Questions in one request influence each other's answers, so the exact set is part
    -- of the setup: 'builtin:<version>' for the nine built-in questions, 'single' for a
    -- question asked alone, '' for faces.
    question_set   TEXT NOT NULL,
    -- Measured on this PC, without warm-up. For estimates of the remaining time.
    photo_ms       REAL,
    UNIQUE (purpose, model, runtime, image_side, prompt_version, question_set)
) STRICT;

CREATE TABLE ai_answer (
    photo_id      INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    revision_id   INTEGER NOT NULL REFERENCES tag_revision ON DELETE CASCADE,
    setup_id      INTEGER NOT NULL REFERENCES analysis_setup,
    probabilities TEXT,                 -- JSON: value key to probability, as the model said
    error         TEXT,                 -- ErrorCode, after all retries
    answered_at   INTEGER NOT NULL,
    PRIMARY KEY (photo_id, revision_id, setup_id),
    CHECK ((probabilities IS NULL) <> (error IS NULL))
) STRICT, WITHOUT ROWID;
CREATE INDEX ai_answer_revision ON ai_answer (revision_id, setup_id);

CREATE TABLE human_answer (
    photo_id   INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    tag_id     INTEGER NOT NULL REFERENCES tag ON DELETE CASCADE,
    value_id   INTEGER NOT NULL REFERENCES tag_value,
    decided_at INTEGER NOT NULL,
    PRIMARY KEY (photo_id, tag_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE review_hold (
    photo_id INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    tag_id   INTEGER NOT NULL REFERENCES tag ON DELETE CASCADE,
    PRIMARY KEY (photo_id, tag_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE review_sample (
    tag_id      INTEGER NOT NULL REFERENCES tag ON DELETE CASCADE,
    photo_id    INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    revision_id INTEGER NOT NULL REFERENCES tag_revision ON DELETE CASCADE,
    correct     INTEGER CHECK (correct IN (0, 1)),
    PRIMARY KEY (tag_id, photo_id, revision_id)
) STRICT, WITHOUT ROWID;

-- DERIVED by potoa_core::tag::resolve from the current revision's answer, or from the
-- latest older one with `outdated` set. No row: not analyzed.
CREATE TABLE photo_tag (
    photo_id     INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    tag_id       INTEGER NOT NULL REFERENCES tag ON DELETE CASCADE,
    state        TEXT NOT NULL CHECK (state IN ('auto', 'unsure', 'human', 'not_applicable', 'failed')),
    value_id     INTEGER REFERENCES tag_value,
    runner_up_id INTEGER REFERENCES tag_value,
    outdated     INTEGER NOT NULL DEFAULT 0 CHECK (outdated IN (0, 1)),  -- older question or setup
    PRIMARY KEY (photo_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX photo_tag_value ON photo_tag (tag_id, value_id, state, photo_id);
CREATE INDEX photo_tag_unsure ON photo_tag (tag_id, runner_up_id, photo_id) WHERE state = 'unsure';

-- Screenshots and documents: tags for ordinary photos and faces do not count there. An
-- unsure or missing photo kind counts as an ordinary photo (RUN-4).
CREATE VIEW not_ordinary AS
    SELECT s.photo_id FROM photo_tag s
    JOIN tag t ON t.id = s.tag_id AND t.builtin_key = 'kind'
    JOIN tag_value v ON v.id = s.value_id AND v.key <> 'photo'
    WHERE s.state IN ('auto', 'human');

CREATE TABLE trial_photo (
    photo_id INTEGER PRIMARY KEY REFERENCES photo ON DELETE CASCADE,
    position INTEGER NOT NULL UNIQUE
) STRICT;

CREATE TABLE trial_result (
    revision_id INTEGER NOT NULL REFERENCES tag_revision ON DELETE CASCADE,
    setup_id    INTEGER NOT NULL REFERENCES analysis_setup,
    finished_at INTEGER NOT NULL,
    PRIMARY KEY (revision_id, setup_id)
) STRICT, WITHOUT ROWID;

-- People -------------------------------------------------------------------

CREATE TABLE person (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
) STRICT;

CREATE TABLE face_cluster (
    id        INTEGER PRIMARY KEY,
    person_id INTEGER REFERENCES person ON DELETE SET NULL
) STRICT;
CREATE INDEX face_cluster_person ON face_cluster (person_id);

CREATE TABLE face_scan (
    photo_id INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    setup_id INTEGER NOT NULL REFERENCES analysis_setup,
    PRIMARY KEY (photo_id, setup_id)
) STRICT, WITHOUT ROWID;

CREATE TABLE face (
    -- Never used again: the window keeps pictures of faces by this number.
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    photo_id   INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    setup_id   INTEGER NOT NULL REFERENCES analysis_setup,
    cluster_id INTEGER REFERENCES face_cluster,
    moved_by_human INTEGER NOT NULL DEFAULT 0 CHECK (moved_by_human IN (0, 1)),
    box_left   REAL NOT NULL,           -- fractions of the upright photo
    box_top    REAL NOT NULL,
    box_width  REAL NOT NULL,
    box_height REAL NOT NULL,
    score      REAL NOT NULL,
    embedding  BLOB NOT NULL CHECK (length(embedding) = 512)   -- 128 little-endian f32
) STRICT;
CREATE INDEX face_photo ON face (photo_id);
CREATE INDEX face_cluster_faces ON face (cluster_id);

-- "Same person?" answers, kept between one face of each side so that they survive
-- regrouping. "Same" joins the groups instead.
CREATE TABLE face_pair_answer (
    face_a INTEGER NOT NULL REFERENCES face ON DELETE CASCADE,
    face_b INTEGER NOT NULL REFERENCES face ON DELETE CASCADE,
    answer TEXT NOT NULL CHECK (answer IN ('different', 'unknown')),
    PRIMARY KEY (face_a, face_b),
    CHECK (face_a < face_b)
) STRICT, WITHOUT ROWID;

-- DERIVED: groups that may be the same person and that nobody answered about. The one
-- with a name is `cluster_a`.
CREATE TABLE face_question (
    cluster_a  INTEGER NOT NULL REFERENCES face_cluster ON DELETE CASCADE,
    cluster_b  INTEGER NOT NULL REFERENCES face_cluster ON DELETE CASCADE,
    similarity REAL NOT NULL,
    PRIMARY KEY (cluster_a, cluster_b)
) STRICT, WITHOUT ROWID;
CREATE INDEX face_question_b ON face_question (cluster_b);

-- Faces that people see: in groups, and not from documents or removed folders.
CREATE VIEW shown_face AS
    SELECT f.id AS face_id, f.photo_id, f.cluster_id, c.person_id,
        f.score * min(f.box_height, 0.2) AS quality   -- clear and large faces first
    FROM face f JOIN face_cluster c ON c.id = f.cluster_id
    JOIN photo p ON p.id = f.photo_id AND p.visible = 1
    WHERE NOT EXISTS (SELECT 1 FROM not_ordinary n WHERE n.photo_id = f.photo_id);

CREATE TABLE human_person (
    photo_id  INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    person_id INTEGER NOT NULL REFERENCES person ON DELETE CASCADE,
    present   INTEGER NOT NULL CHECK (present IN (0, 1)),
    PRIMARY KEY (photo_id, person_id)
) STRICT, WITHOUT ROWID;

-- DERIVED from clusters, face_question and human_person.
CREATE TABLE photo_person (
    photo_id  INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    person_id INTEGER NOT NULL REFERENCES person ON DELETE CASCADE,
    state     TEXT NOT NULL CHECK (state IN ('auto', 'unsure', 'human_yes', 'human_no')),
    PRIMARY KEY (photo_id, person_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX photo_person_person ON photo_person (person_id, state, photo_id);

-- Undo ---------------------------------------------------------------------

-- One step of what a person did inside the app. Undo puts `before` back.
CREATE TABLE change_batch (
    id        INTEGER PRIMARY KEY,
    kind      TEXT NOT NULL CHECK (kind IN ('tags', 'people', 'dates', 'review', 'merge', 'split', 'pair_answer')),
    count     INTEGER NOT NULL,          -- photos, faces or groups that changed
    at        INTEGER NOT NULL,
    undone_at INTEGER
) STRICT;

CREATE TABLE change_item (
    batch_id INTEGER NOT NULL REFERENCES change_batch ON DELETE CASCADE,
    seq      INTEGER NOT NULL,
    before   TEXT NOT NULL,             -- JSON, typed in potoa-store
    PRIMARY KEY (batch_id, seq)
) STRICT, WITHOUT ROWID;

-- Jobs ---------------------------------------------------------------------

-- Remaining work is never listed: it is what the scope covers and the result tables lack, so a killed app loses nothing but the batch in memory.
CREATE TABLE job (
    id         INTEGER PRIMARY KEY,
    kind       TEXT NOT NULL CHECK (kind IN ('import', 'trial', 'tags', 'faces', 'save', 'restore')),
    status     TEXT NOT NULL CHECK (status IN ('queued', 'running', 'paused', 'interrupted', 'done', 'failed', 'cancelled')),
    pause_code TEXT,                    -- ErrorCode when the app paused by itself
    scope      TEXT NOT NULL,           -- JSON, typed in potoa-engine
    total      INTEGER,                 -- what was left at the start: progress counts from here
    created_at INTEGER NOT NULL,
    ended_at   INTEGER
) STRICT;
CREATE INDEX job_open ON job (status) WHERE ended_at IS NULL;

-- Photos of a job that was started for a fixed set: new photos, or the search result at
-- that moment. A job without rows here covers the whole library.
CREATE TABLE job_photo (
    job_id   INTEGER NOT NULL REFERENCES job ON DELETE CASCADE,
    photo_id INTEGER NOT NULL REFERENCES photo ON DELETE CASCADE,
    PRIMARY KEY (job_id, photo_id)
) STRICT, WITHOUT ROWID;

-- Writing to files ---------------------------------------------------------

CREATE TABLE save_run (
    id           INTEGER PRIMARY KEY,
    options      TEXT NOT NULL,         -- JSON SaveOptions
    target       TEXT NOT NULL,         -- JSON SaveTarget, for the history
    status       TEXT NOT NULL CHECK (status IN
        ('running', 'interrupted', 'done', 'restoring', 'restore_interrupted', 'restored')),
    started_at   INTEGER NOT NULL,
    ended_at     INTEGER
) STRICT;

CREATE TABLE save_item (
    run_id        INTEGER NOT NULL REFERENCES save_run,
    file_id       INTEGER NOT NULL REFERENCES photo_file,
    target_path   TEXT NOT NULL,        -- the photo, or the .xmp next to a RAW
    -- 'replacing' and 'restoring' are written before the file is touched. After a crash the
    -- hashes tell whether it still is the old one or already the new one.
    step          TEXT NOT NULL CHECK (step IN
        ('planned', 'replacing', 'saved', 'skipped', 'failed',
         'restoring', 'restored', 'restore_skipped')),
    code          TEXT,                 -- ErrorCode
    before        TEXT NOT NULL,        -- JSON: fields, owned keywords, SHA-256, time
    after         TEXT NOT NULL,        -- JSON: words, fields, owned keywords
    saved_hash    TEXT,                 -- SHA-256 of the file the save wrote
    restored_hash TEXT,                 -- SHA-256 of the file the restore wrote
    PRIMARY KEY (run_id, file_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX save_item_file ON save_item (file_id);

-- Keywords in a file that came from the app. Only these may be removed again.
CREATE TABLE written_keyword (
    file_id INTEGER NOT NULL REFERENCES photo_file,
    keyword TEXT NOT NULL,
    PRIMARY KEY (file_id, keyword)
) STRICT, WITHOUT ROWID;
