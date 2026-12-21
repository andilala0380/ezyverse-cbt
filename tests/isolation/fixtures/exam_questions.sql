-- Satu ujian per tenant A dan B beserta daftar soalnya. Berkas ini berjalan paling awal di antara
-- berkas ujian dan bank soal (urut nama), sebelum exam_types.sql, jadi jenis ujian, paket, dan
-- soalnya memakai ID tersendiri; mapel dan guru sama dengan question_options.sql. Data dan hash
-- sintetis.
INSERT INTO subjects (tenant_id, id, code, name) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000260a1', 'IND', 'Bahasa Indonesia'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000260b1', 'IND', 'Bahasa Indonesia')
ON CONFLICT DO NOTHING;
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000262a1', 'guru-paket-a', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000262b1', 'guru-paket-b', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru')
ON CONFLICT DO NOTHING;
INSERT INTO exam_types (tenant_id, id, code, name) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000269a1', 'ULH', 'Ulangan Harian'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000269b1', 'ULH', 'Ulangan Harian');
INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level, exam_type_id,
                               owner_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000269a2', 'IND-X-ULH-001', 'Ulangan Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260a1', 10, '0193a000-0000-7000-8000-0000000269a1', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000269b2', 'IND-VII-ULH-001', 'Ulangan Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260b1', 7, '0193a000-0000-7000-8000-0000000269b1', '0193a000-0000-7000-8000-0000000262b1');
INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000269a3', '0193a000-0000-7000-8000-0000000269a2', 'essay', 'Tuliskan ide pokok paragraf.', 1, '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000269b3', '0193a000-0000-7000-8000-0000000269b2', 'essay', 'Tuliskan amanat cerita.', 1, '0193a000-0000-7000-8000-0000000262b1');
INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id, duration_minutes,
                   kkm, token, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000268a1', 'Ulangan Harian Bahasa Indonesia', '0193a000-0000-7000-8000-0000000260a1', '0193a000-0000-7000-8000-0000000269a1',
     '0193a000-0000-7000-8000-0000000269a2', 45, 75, '481516', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000268b1', 'Ulangan Harian Bahasa Indonesia', '0193a000-0000-7000-8000-0000000260b1', '0193a000-0000-7000-8000-0000000269b1',
     '0193a000-0000-7000-8000-0000000269b2', 40, 70, '234200', '0193a000-0000-7000-8000-0000000262b1');
INSERT INTO exam_questions (tenant_id, exam_id, question_id, sort_order) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000268a1', '0193a000-0000-7000-8000-0000000269a3', 1),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000268b1', '0193a000-0000-7000-8000-0000000269b3', 1);
