-- Satu permintaan perangkat per tenant A dan B. Berkas ini berjalan paling awal di antara berkas
-- ujian (urut nama), jadi mapel dan guru diisi dengan nilai yang sama seperti exams.sql, sedangkan
-- jenis ujian, paket, ujian, siswa, dan akunnya memakai ID tersendiri; kelas dari classes.sql.
-- Data, hash, dan ciphertext sintetis.
INSERT INTO subjects (tenant_id, id, code, name) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000260a1', 'IND', 'Bahasa Indonesia'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000260b1', 'IND', 'Bahasa Indonesia')
ON CONFLICT DO NOTHING;
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000262a1', 'guru-paket-a', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000262b1', 'guru-paket-b', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru')
ON CONFLICT DO NOTHING;
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000310a1', 'siswa-perangkat-a', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000310b1', 'siswa-perangkat-b', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa');
INSERT INTO students (tenant_id, id, user_id, name, religion, class_id, card_password_enc) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000310a2',
     '0193a000-0000-7000-8000-0000000310a1', 'Perangkat Sintetis A', NULL,
     '0193a000-0000-7000-8000-0000000170a1', decode(repeat('07', 40), 'hex')),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000310b2',
     '0193a000-0000-7000-8000-0000000310b1', 'Perangkat Sintetis B', NULL,
     '0193a000-0000-7000-8000-0000000170b1', decode(repeat('07', 40), 'hex'));
INSERT INTO exam_types (tenant_id, id, code, name) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000310a3', 'PRK', 'Ujian Perangkat'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000310b3', 'PRK', 'Ujian Perangkat');
INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level, exam_type_id,
                               owner_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000310a4', 'IND-X-PRK-001', 'Paket Perangkat',
     '0193a000-0000-7000-8000-0000000260a1', 10, '0193a000-0000-7000-8000-0000000310a3', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000310b4', 'IND-VII-PRK-001', 'Paket Perangkat',
     '0193a000-0000-7000-8000-0000000260b1', 7, '0193a000-0000-7000-8000-0000000310b3', '0193a000-0000-7000-8000-0000000262b1');
INSERT INTO exams (tenant_id, id, title, subject_id, exam_type_id, package_id, duration_minutes,
                   kkm, religion_filter, late_cut, token, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000310a5', 'Ujian Perangkat', '0193a000-0000-7000-8000-0000000260a1', '0193a000-0000-7000-8000-0000000310a3',
     '0193a000-0000-7000-8000-0000000310a4', 60, 75, NULL, false, '975310', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000310b5', 'Ujian Perangkat', '0193a000-0000-7000-8000-0000000260b1', '0193a000-0000-7000-8000-0000000310b3',
     '0193a000-0000-7000-8000-0000000310b4', 60, 75, NULL, false, '864202', '0193a000-0000-7000-8000-0000000262b1');
INSERT INTO device_change_requests (tenant_id, id, exam_id, student_id, kind, device_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000310a6',
     '0193a000-0000-7000-8000-0000000310a5', '0193a000-0000-7000-8000-0000000310a2',
     'device_change', 'perangkat-a'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000310b6',
     '0193a000-0000-7000-8000-0000000310b5', '0193a000-0000-7000-8000-0000000310b2',
     'login_reset', 'perangkat-b');
