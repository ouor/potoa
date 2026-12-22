-- One row at least in every table, as version 1 wrote it.
INSERT INTO setting VALUES ('settings', '{"theme":"dark"}');
INSERT INTO folder VALUES (1, 'C:\사진', 'c:\사진', 1, 1, 1700000000000);
INSERT INTO skipped_kind VALUES (1, 'gif', 'unsupported', 3);
INSERT INTO place VALUES (1, NULL, 'country', '대한민국', 'KR'), (2, 1, 'region', '제주특별자치도', 'KR'),
    (3, 2, 'city', '제주시', 'KR');
INSERT INTO photo (id, fingerprint, format, width, height, latitude, longitude, country_id, region_id, city_id,
        auto_date_start, auto_date_end, auto_date_precision, auto_date_source,
        human_date_start, human_date_end, human_date_precision, main_folder_key, main_name_key, ratio, created_at)
    VALUES (1, 'jpeg:4000:3000:image:a', 'jpeg', 4000, 3000, 33.5, 126.5, 1, 2, 3,
            1400000000, 1400000001, 4, 'capture', NULL, NULL, NULL, 'c:\사진', 'a.jpg', 1.3333, 1700000000000),
        (2, 'raw:6000:4000:file:b', 'raw', 6000, 4000, NULL, NULL, NULL, NULL, NULL,
            NULL, NULL, NULL, NULL, 1577836800, 1609459200, 1, 'c:\사진', 'b.cr2', 1.5, 1700000000001);
INSERT INTO photo_file (id, photo_id, folder_id, path, path_key, size, modified_ns, status, fields, parsed_name,
        rules_version, origin, account, post_id, name_date_start, name_date_precision, name_date_source)
    VALUES (1, 1, 1, 'C:\사진\a.jpg', 'c:\사진\a.jpg', 1000, 1, 'present', '{"xmp_subject":["바다"]}', 'a.jpg',
            1, 'x', 'someone', '123', 1400000000, 3, 'post'),
        (2, 2, 1, 'C:\사진\b.cr2', 'c:\사진\b.cr2', 2000, 2, 'missing', '{}', 'b.cr2',
            1, 'unknown', NULL, NULL, NULL, NULL, NULL);
INSERT INTO file_problem VALUES ('c:\사진\b.cr2', 'decode', 'C:\사진\b.cr2', 2, 'fileCorrupt', 2000, 2, 1700000000002);
INSERT INTO edit_question VALUES (1, 2, 'different');
INSERT INTO tag VALUES (1, 'kind', '사진 종류', 'choice', 'everything', 'active', 1, 'normal', 0, 1),
    (2, NULL, '컵', 'yes_no', 'ordinary_photos', 'draft', 0, 'strict', 1, 2);
INSERT INTO tag_value VALUES (1, 1, 'photo', '일반 사진', 'normal', NULL, 0), (2, 1, 'document', '문서', 'normal', '문서', 1),
    (3, 2, 'yes', '컵', 'yes', '컵', 0), (4, 2, 'no', '아님', 'no', NULL, 1);
INSERT INTO tag_revision VALUES (1, 1, 'What is it?', '{"photo":"a photo"}', 1, 1, 1700000000000),
    (2, 2, '컵인가?', '{"yes":"컵"}', 0, 0, 1700000000003);
INSERT INTO analysis_setup VALUES (1, 'tags', 'model', 'llama.cpp', 512, 1, 'builtin:1', 120.5),
    (2, 'faces', 'yunet', 'onnxruntime-cpu', 1280, 0, '', NULL);
INSERT INTO ai_answer VALUES (1, 1, 1, '{"photo":0.9,"document":0.1}', NULL, 1700000000004),
    (2, 1, 1, NULL, 'modelTimeout', 1700000000005);
INSERT INTO human_answer VALUES (1, 2, 3, 1700000000006);
INSERT INTO review_hold VALUES (2, 1);
INSERT INTO review_sample VALUES (1, 1, 1, 1);
INSERT INTO photo_tag VALUES (1, 1, 'auto', 1, 2, 0), (1, 2, 'human', 3, NULL, 0), (2, 1, 'failed', NULL, NULL, 1);
INSERT INTO trial_photo VALUES (1, 0);
INSERT INTO trial_result VALUES (1, 1, 1700000000007);
INSERT INTO person VALUES (1, '첫째'), (2, '둘째');
INSERT INTO face_cluster VALUES (1, 1), (2, NULL);
INSERT INTO face_scan VALUES (1, 2);
INSERT INTO face VALUES (1, 1, 2, 1, 1, 0.1, 0.1, 0.2, 0.2, 0.9, zeroblob(512)),
    (2, 1, 2, 2, 0, 0.5, 0.1, 0.2, 0.2, 0.8, zeroblob(512));
INSERT INTO face_pair_answer VALUES (1, 2, 'different');
INSERT INTO face_question VALUES (1, 2, 0.5);
INSERT INTO human_person VALUES (2, 1, 1), (1, 2, 0);
INSERT INTO photo_person VALUES (1, 1, 'auto'), (2, 1, 'human_yes'), (1, 2, 'human_no');
INSERT INTO job VALUES (1, 'tags', 'interrupted', NULL, '{}', 2, 1700000000008, NULL),
    (2, 'save', 'done', NULL, '{}', 1, 1700000000009, 1700000000010);
INSERT INTO job_photo VALUES (1, 2);
INSERT INTO save_run VALUES (1, '{"humanOnly":false}', '{"type":"allChanges"}', 'done', 1700000000009, 1700000000010);
INSERT INTO save_item VALUES (1, 1, 'C:\사진\a.jpg', 'saved', NULL, '{"fields":{}}', '{"words":["바다"]}', 'aa', NULL);
INSERT INTO written_keyword VALUES (1, '바다');
