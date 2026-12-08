-- Satu sesi per tenant A dan B. Pengguna induknya juga diisi di sini (dan di login_logs.sql) karena
-- berkas ini berjalan sebelum users.sql (urut nama); ketiganya memakai ON CONFLICT DO NOTHING. Sesi
-- yang sama juga diisi session_active_roles.sql, yang berjalan lebih dulu.
-- Data sintetis.
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000151a1', 'siswa-a',
     '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000151b1', 'siswa-b',
     '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa')
ON CONFLICT DO NOTHING;

INSERT INTO sessions (tenant_id, id, user_id, refresh_token_hash, expires_at) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000152a1',
     '0193a000-0000-7000-8000-0000000151a1', 'hash-sintetis-a', now() + interval '7 days'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000152b1',
     '0193a000-0000-7000-8000-0000000151b1', 'hash-sintetis-b', now() + interval '7 days')
ON CONFLICT DO NOTHING;
