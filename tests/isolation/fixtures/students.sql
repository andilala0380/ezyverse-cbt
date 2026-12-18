-- Satu siswa per tenant A dan B. Pengguna (sessions.sql), kelas (classes.sql), dan ruang (rooms.sql)
-- induknya diisi berkas yang berjalan lebih dulu (urut nama). Data dan ciphertext sintetis.
INSERT INTO students (tenant_id, id, user_id, nisn, name, religion, class_id, room_id,
                      card_password_enc) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000220a1',
     '0193a000-0000-7000-8000-0000000151a1', '0000000001', 'Siswa Sintetis A', NULL,
     '0193a000-0000-7000-8000-0000000170a1', '0193a000-0000-7000-8000-0000000210a1',
     decode(repeat('01', 40), 'hex')),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000220b1',
     '0193a000-0000-7000-8000-0000000151b1', NULL, 'Siswa Sintetis B', NULL,
     '0193a000-0000-7000-8000-0000000170b1', NULL,
     decode(repeat('02', 40), 'hex'));
