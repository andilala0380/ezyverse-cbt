-- Satu login gagal per tenant A dan B; data dan alamat IP sintetis (RFC 5737). Pengguna induknya
-- diisi di sini karena berkas ini berjalan sebelum sessions.sql dan users.sql (urut nama); keduanya
-- memakai ON CONFLICT DO NOTHING.
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000151a1', 'siswa-a',
     '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000151b1', 'siswa-b',
     '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa')
ON CONFLICT DO NOTHING;

INSERT INTO login_logs (tenant_id, id, user_id, outcome, ip) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000154a1',
     '0193a000-0000-7000-8000-0000000151a1', 'invalid_credentials', '192.0.2.1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000154b1',
     '0193a000-0000-7000-8000-0000000151b1', 'invalid_credentials', '192.0.2.2');
