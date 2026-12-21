-- Satu soal esai per tenant A dan B di paket dari question_package_shares.sql, merujuk wacana dari
-- passages.sql. Soal berkunci opsi, Benar/Salah Majemuk, dan Menjodohkan diisi
-- question_options.sql yang berjalan lebih dulu (urut nama). Data sintetis.
INSERT INTO questions (tenant_id, id, package_id, passage_id, type, content, explanation, weight,
                       sort_order, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000263a4', '0193a000-0000-7000-8000-0000000261a1', '0193a000-0000-7000-8000-0000000267a1', 'essay', 'Tulis paragraf deskripsi tentang sekolahmu.', 'Rubrik: struktur, ejaan, isi.', 2, 4, '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000263b4', '0193a000-0000-7000-8000-0000000261b1', '0193a000-0000-7000-8000-0000000267b1', 'essay', 'Tulis paragraf narasi tentang liburanmu.', NULL, 1.5, 4, '0193a000-0000-7000-8000-0000000262b1');
