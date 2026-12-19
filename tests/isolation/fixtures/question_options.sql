-- Satu opsi benar dan satu salah untuk soal PG per tenant A dan B. Berkas ini berjalan paling awal
-- di antara berkas soal (urut nama), jadi induknya diisi di sini: mapel, guru, dan paket yang sama
-- dengan question_package_shares.sql, serta soal PG, Benar/Salah Majemuk, dan Menjodohkan yang
-- dipakai question_statements.sql dan question_pairs.sql. Jenis ujian dari exam_types.sql. Data dan
-- hash sintetis.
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
INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000263a1', '0193a000-0000-7000-8000-0000000261a1', 'multiple_choice', 'Sinonim kata "cerdas" adalah …', 1, '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000263a2', '0193a000-0000-7000-8000-0000000261a1', 'multiple_true_false', 'Tentukan benar atau salah.', 2, '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000263a3', '0193a000-0000-7000-8000-0000000261a1', 'matching', 'Jodohkan kata dan lawan katanya.', 3, '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000263b1', '0193a000-0000-7000-8000-0000000261b1', 'multiple_choice', 'Antonim kata "tinggi" adalah …', 1, '0193a000-0000-7000-8000-0000000262b1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000263b2', '0193a000-0000-7000-8000-0000000261b1', 'multiple_true_false', 'Tentukan benar atau salah.', 2, '0193a000-0000-7000-8000-0000000262b1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000263b3', '0193a000-0000-7000-8000-0000000261b1', 'matching', 'Jodohkan kata dan sinonimnya.', 3, '0193a000-0000-7000-8000-0000000262b1')
ON CONFLICT DO NOTHING;
INSERT INTO question_options (tenant_id, id, question_id, sort_order, content, is_correct) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000264a1', '0193a000-0000-7000-8000-0000000263a1', 1, 'Pandai', true),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000264a2', '0193a000-0000-7000-8000-0000000263a1', 2, 'Malas', false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000264b1', '0193a000-0000-7000-8000-0000000263b1', 1, 'Rendah', true),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000264b2', '0193a000-0000-7000-8000-0000000263b1', 2, 'Jangkung', false);
