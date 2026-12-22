-- Faces are looked for only after somebody was asked (PRD PPL-10). Until now "yes" was only
-- the default, so it counts when faces were looked for already.
UPDATE setting SET value = json_set(value, '$.facesEnabled', json('null'))
    WHERE key = 'settings' AND json_valid(value) AND json_extract(value, '$.facesEnabled') = 1
      AND NOT EXISTS (SELECT 1 FROM face_scan);

UPDATE job SET status = 'cancelled', ended_at = created_at
    WHERE kind = 'faces' AND ended_at IS NULL AND NOT EXISTS (SELECT 1 FROM face_scan);

-- "다른 사람이에요" to "이 얼굴이 민준인가요?" (PRD PPL-11)
CREATE TABLE face_not_person (
    face_id   INTEGER NOT NULL REFERENCES face ON DELETE CASCADE,
    person_id INTEGER NOT NULL REFERENCES person ON DELETE CASCADE,
    PRIMARY KEY (face_id, person_id)
) STRICT, WITHOUT ROWID;
