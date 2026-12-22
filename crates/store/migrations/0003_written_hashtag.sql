-- Hashtags in the description of a file that came from the app, like "#바다". The same rule
-- as for written_keyword: only these may be removed again. What older versions wrote is not
-- known and stays.
CREATE TABLE written_hashtag (
    file_id INTEGER NOT NULL REFERENCES photo_file,
    hashtag TEXT NOT NULL,
    PRIMARY KEY (file_id, hashtag)
) STRICT, WITHOUT ROWID;
