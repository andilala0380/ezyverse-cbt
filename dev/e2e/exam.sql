-- Data ujian sintetis untuk E2E alur 2 (FE §19, F1-13.3) di tenant sekolah-a: `e2e-siswa` menjadi siswa
-- kelas XII-E2E, dan `e2e-admin` memiliki paket berisi 10 soal pilihan ganda. Ujiannya dibuat setiap
-- jalan oleh `frontend/e2e/exam-*.spec.ts` dan `anticheat.spec.ts`. Dijalankan setelah `users.sql`; aman
-- dijalankan ulang.
-- `card_password_enc` berisi nol: password Kartu Login akun ini tidak dapat dibaca.

INSERT INTO classes (tenant_id, id, class_code, grade_level)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e051', 'XII-E2E', 12)
ON CONFLICT DO NOTHING;

INSERT INTO exam_session_slots (tenant_id, id, name)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e052', 'Sesi E2E')
ON CONFLICT DO NOTHING;

INSERT INTO subjects (tenant_id, id, code, name)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e053', 'E2E', 'Mapel E2E')
ON CONFLICT DO NOTHING;

INSERT INTO exam_types (tenant_id, id, code, name)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e054', 'E2E', 'Ujian E2E')
ON CONFLICT DO NOTHING;

INSERT INTO students (tenant_id, id, user_id, name, religion, class_id, session_slot_id, card_password_enc)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e055',
        '0193a000-0000-7000-8000-000000e2e011', 'Siswa E2E', 'Islam',
        '0193a000-0000-7000-8000-000000e2e051', '0193a000-0000-7000-8000-000000e2e052',
        decode(repeat('00', 32), 'hex'))
ON CONFLICT DO NOTHING;

-- `e2e-siswa-b` sendirian di kelasnya: reset login masuk ke ujian hari itu yang paling awal, sehingga
-- ujian sisa tes lain tidak boleh ikut terpilih (F2-05.1).
INSERT INTO classes (tenant_id, id, class_code, grade_level)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e058', 'E2E-PERANGKAT', 12)
ON CONFLICT DO NOTHING;

INSERT INTO students (tenant_id, id, user_id, name, religion, class_id, session_slot_id, card_password_enc)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e059',
        '0193a000-0000-7000-8000-000000e2e015', 'Siswa Perangkat', 'Islam',
        '0193a000-0000-7000-8000-000000e2e058', '0193a000-0000-7000-8000-000000e2e052',
        decode(repeat('00', 32), 'hex'))
ON CONFLICT DO NOTHING;

INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level, exam_type_id, owner_id)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e056', 'E2E-XII-E2E-001',
        'Paket E2E', '0193a000-0000-7000-8000-000000e2e053', 12, '0193a000-0000-7000-8000-000000e2e054',
        '0193a000-0000-7000-8000-000000e2e013')
ON CONFLICT DO NOTHING;

-- Kode di atas memakai nomor 1, jadi paket berikutnya yang dibuat lewat API mulai dari 2.
INSERT INTO question_package_counters (tenant_id, prefix, last_number)
VALUES ('0193a000-0000-7000-8000-00000000a001', 'E2E-XII-E2E', 1)
ON CONFLICT DO NOTHING;

INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by)
SELECT '0193a000-0000-7000-8000-00000000a001',
       ('0193a000-0000-7000-8000-0000e2e06' || lpad(n::text, 3, '0'))::uuid,
       '0193a000-0000-7000-8000-000000e2e056', 'multiple_choice', 'Pertanyaan ' || n, n,
       '0193a000-0000-7000-8000-000000e2e013'
FROM generate_series(1, 10) AS n
ON CONFLICT DO NOTHING;

INSERT INTO question_options (tenant_id, id, question_id, sort_order, content, is_correct)
SELECT '0193a000-0000-7000-8000-00000000a001',
       ('0193a000-0000-7000-8000-0000e2e7' || k || lpad(n::text, 3, '0'))::uuid,
       ('0193a000-0000-7000-8000-0000e2e06' || lpad(n::text, 3, '0'))::uuid,
       k, 'Pilihan ' || chr(64 + k), k = 1
FROM generate_series(1, 10) AS n, generate_series(1, 4) AS k
ON CONFLICT DO NOTHING;

-- Paket kedua dengan satu soal tanpa kunci, untuk badge dan banner *Tanpa Kunci* (PRD QB-11, F1-15.3).
-- API tidak dapat membuatnya karena menyimpan soal selalu mewajibkan kunci.
INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level, exam_type_id, owner_id)
VALUES ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e057', 'E2E-XI-E2E-001',
        'Paket E2E Tanpa Kunci', '0193a000-0000-7000-8000-000000e2e053', 11,
        '0193a000-0000-7000-8000-000000e2e054', '0193a000-0000-7000-8000-000000e2e013')
ON CONFLICT DO NOTHING;

INSERT INTO question_package_counters (tenant_id, prefix, last_number)
VALUES ('0193a000-0000-7000-8000-00000000a001', 'E2E-XI-E2E', 1)
ON CONFLICT DO NOTHING;

INSERT INTO questions (tenant_id, id, package_id, type, content, sort_order, created_by)
SELECT '0193a000-0000-7000-8000-00000000a001',
       ('0193a000-0000-7000-8000-0000e2e06' || lpad(n::text, 3, '0'))::uuid,
       '0193a000-0000-7000-8000-000000e2e057', 'multiple_choice', 'Contoh ' || n, n - 100,
       '0193a000-0000-7000-8000-000000e2e013'
FROM generate_series(101, 102) AS n
ON CONFLICT DO NOTHING;

INSERT INTO question_options (tenant_id, id, question_id, sort_order, content, is_correct)
SELECT '0193a000-0000-7000-8000-00000000a001',
       ('0193a000-0000-7000-8000-0000e2e7' || k || lpad(n::text, 3, '0'))::uuid,
       ('0193a000-0000-7000-8000-0000e2e06' || lpad(n::text, 3, '0'))::uuid,
       k, 'Pilihan ' || chr(64 + k), n = 101 AND k = 1
FROM generate_series(101, 102) AS n, generate_series(1, 4) AS k
ON CONFLICT DO NOTHING;
