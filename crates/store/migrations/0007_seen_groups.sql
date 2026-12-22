-- The numbers of groups and people are never used again: a window that is still open may
-- hold one that is gone, and must not name somebody else with it.
DROP VIEW shown_face;

CREATE TABLE person_new (
    id   INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE
) STRICT;
INSERT INTO person_new (id, name) SELECT id, name FROM person;
DROP TABLE person;
ALTER TABLE person_new RENAME TO person;

CREATE TABLE face_cluster_new (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    person_id INTEGER REFERENCES person ON DELETE SET NULL
) STRICT;
INSERT INTO face_cluster_new (id, person_id) SELECT id, person_id FROM face_cluster;
DROP TABLE face_cluster;
ALTER TABLE face_cluster_new RENAME TO face_cluster;
CREATE INDEX face_cluster_person ON face_cluster (person_id);

-- Faces that people see: in groups, and not from documents or removed folders.
CREATE VIEW shown_face AS
    SELECT f.id AS face_id, f.photo_id, f.cluster_id, c.person_id,
        f.score * min(f.box_height, 0.2) AS quality   -- clear and large faces first
    FROM face f JOIN face_cluster c ON c.id = f.cluster_id
    JOIN photo p ON p.id = f.photo_id AND p.visible = 1
    WHERE NOT EXISTS (SELECT 1 FROM not_ordinary n WHERE n.photo_id = f.photo_id);

-- From now on only the stored answer says whether faces may be looked for. Where they were
-- looked for already it was "yes", also when no setting was ever stored.
INSERT INTO setting (key, value)
    SELECT 'settings', '{"theme":"system","facesEnabled":true,"setupStep":"folder","dismissed":[]}'
    WHERE EXISTS (SELECT 1 FROM face_scan) AND NOT EXISTS (SELECT 1 FROM setting WHERE key = 'settings');
UPDATE setting SET value = json_set(value, '$.facesEnabled', json('true'))
    WHERE key = 'settings' AND json_valid(value) AND json_type(value, '$.facesEnabled') = 'null'
      AND EXISTS (SELECT 1 FROM face_scan);
