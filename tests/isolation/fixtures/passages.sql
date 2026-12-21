-- Satu wacana per tenant A dan B di paket dari question_package_shares.sql. Berkas ini berjalan
-- sebelum berkas paket dan soal (urut nama), jadi mapel, guru, dan paketnya diisi di sini juga
-- dengan nilai yang sama. Soal esai di questions.sql merujuk wacana ini. Jenis ujian dari
-- exam_types.sql. Data dan hash sintetis.
INSERT INTO subjects (tenant_id, id, code, name) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000260a1', 'IND', 'Bahasa Indonesia'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000260b1', 'IND', 'Bahasa Indonesia')
ON CONFLICT DO NOTHING;
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000262a1', 'guru-paket-a', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000262b1', 'guru-paket-b', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'guru')
ON CONFLICT DO NOTHING;
INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level, exam_type_id,
                               owner_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000261a1', 'IND-X-PSAT-001', 'Paket Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260a1', 10, '0193a000-0000-7000-8000-0000000190a1', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000261b1', 'IND-VII-PSAT-001', 'Paket Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260b1', 7, '0193a000-0000-7000-8000-0000000190b1', '0193a000-0000-7000-8000-0000000262b1')
ON CONFLICT DO NOTHING;
INSERT INTO passages (tenant_id, id, package_id, title, content, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000267a1', '0193a000-0000-7000-8000-0000000261a1', 'Teks deskripsi', 'Bacalah teks berikut untuk menjawab soal.', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000267b1', '0193a000-0000-7000-8000-0000000261b1', 'Teks narasi', 'Bacalah cerita berikut dengan saksama.', '0193a000-0000-7000-8000-0000000262b1');
