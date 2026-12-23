-- Satu indikasi fokus per tenant A dan B. Berkas ini berjalan sebelum exam_participants.sql (urut
-- nama), jadi peserta induknya beserta siswa dan akunnya diisi di sini dengan ID tersendiri; ujian
-- dari exam_classes.sql, kelas dari classes.sql. Data, hash, dan ciphertext sintetis.
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000280a1', 'siswa-indikasi-a', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000280b1', 'siswa-indikasi-b', '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa');
INSERT INTO students (tenant_id, id, user_id, name, religion, class_id, card_password_enc) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000280a2',
     '0193a000-0000-7000-8000-0000000280a1', 'Indikasi Sintetis A', NULL,
     '0193a000-0000-7000-8000-0000000170a1', decode(repeat('05', 40), 'hex')),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000280b2',
     '0193a000-0000-7000-8000-0000000280b1', 'Indikasi Sintetis B', NULL,
     '0193a000-0000-7000-8000-0000000170b1', decode(repeat('06', 40), 'hex'));
INSERT INTO exam_participants (tenant_id, id, exam_id, student_id, status, started_at) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000280a3',
     '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000280a2',
     'berlangsung', '2027-01-11 07:35:00+07'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000280b3',
     '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000280b2',
     'berlangsung', '2027-01-11 07:40:00+07');
INSERT INTO exam_focus_indicators (tenant_id, id, exam_id, participant_id, client_event_id, type,
                                   occurred_at) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000280a4',
     '0193a000-0000-7000-8000-0000000270a3', '0193a000-0000-7000-8000-0000000280a3',
     '0193a000-0000-7000-8000-0000000280a5', 'render_stalled', now()),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000280b4',
     '0193a000-0000-7000-8000-0000000270b3', '0193a000-0000-7000-8000-0000000280b3',
     '0193a000-0000-7000-8000-0000000280b5', 'focus_api_spoofed', now());
