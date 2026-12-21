-- Satu peserta per tenant A dan B di ujian exam_classes.sql (berjalan lebih dulu, urut nama).
-- Siswa dan akunnya memakai ID tersendiri karena students.sql dan users.sql berjalan sesudahnya;
-- kelasnya dari classes.sql. Data, hash, dan ciphertext sintetis.
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000271a1', 'siswa-peserta-a', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000271b1', 'siswa-peserta-b', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa');
INSERT INTO students (tenant_id, id, user_id, name, religion, class_id, card_password_enc) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000271a2',
     '0193a000-0000-7000-8000-0000000271a1', 'Peserta Sintetis A', 'Islam',
     '0193a000-0000-7000-8000-0000000170a1', decode(repeat('03', 40), 'hex')),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000271b2',
     '0193a000-0000-7000-8000-0000000271b1', 'Peserta Sintetis B', NULL,
     '0193a000-0000-7000-8000-0000000170b1', decode(repeat('04', 40), 'hex'));
INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status, started_at, finished_at) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000271a3',
     '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000271a2',
     'selesai', '2027-01-11 07:35:00+07', '2027-01-11 08:20:00+07'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000271b3',
     '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000271b2',
     'terjadwal', NULL, NULL);
