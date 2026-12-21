-- Satu ujian per tenant A dan B beserta kelas pesertanya (kelas dari classes.sql). Berkas ini
-- berjalan paling awal di antara berkas ujian dan bank soal (urut nama), jadi mapel dan guru diisi
-- dengan nilai yang sama seperti exams.sql, sedangkan jenis ujian, paket, dan ujiannya memakai ID
-- tersendiri; exam_session_windows.sql memakai ujian yang sama. Data dan hash sintetis.
INSERT INTO subjects (tenant_id, id, code, name) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000260a1', 'IND', 'Bahasa Indonesia'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000260b1', 'IND', 'Bahasa Indonesia')
ON CONFLICT DO NOTHING;
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000262a1', 'guru-paket-a', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000262b1', 'guru-paket-b', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru')
ON CONFLICT DO NOTHING;
INSERT INTO exam_types (tenant_id, id, code, name) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000270a1', 'PH', 'Penilaian Harian'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000270b1', 'PH', 'Penilaian Harian');
INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level, exam_type_id,
                               owner_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000270a2', 'IND-X-PH-001', 'Penilaian Harian Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260a1', 10, '0193a000-0000-7000-8000-0000000270a1', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000270b2', 'IND-VII-PH-001', 'Penilaian Harian Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260b1', 7, '0193a000-0000-7000-8000-0000000270b1', '0193a000-0000-7000-8000-0000000262b1');
INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id, duration_minutes,
                   kkm, religion_filter, late_cut, token, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000270a3', 'Penilaian Harian Bahasa Indonesia', '0193a000-0000-7000-8000-0000000260a1', '0193a000-0000-7000-8000-0000000270a1',
     '0193a000-0000-7000-8000-0000000270a2', 60, 75, 'Islam', true, '135790', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000270b3', 'Penilaian Harian Bahasa Indonesia', '0193a000-0000-7000-8000-0000000260b1', '0193a000-0000-7000-8000-0000000270b1',
     '0193a000-0000-7000-8000-0000000270b2', 60, 70, NULL, false, '246802', '0193a000-0000-7000-8000-0000000262b1');
INSERT INTO exam_classes (tenant_id, exam_id, class_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000170a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000170b1');
