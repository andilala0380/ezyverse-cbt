-- Induk paket berikut diisi question_package_shares.sql yang berjalan lebih dulu (urut nama).
INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level, exam_type_id,
                               owner_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000261a1', 'IND-X-PSAT-001', 'Paket Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260a1', 10, '0193a000-0000-7000-8000-0000000190a1', '0193a000-0000-7000-8000-0000000262a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000261b1', 'IND-VII-PSAT-001', 'Paket Bahasa Indonesia',
     '0193a000-0000-7000-8000-0000000260b1', 7, '0193a000-0000-7000-8000-0000000190b1', '0193a000-0000-7000-8000-0000000262b1')
ON CONFLICT DO NOTHING;
