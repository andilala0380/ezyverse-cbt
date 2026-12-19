-- Satu kunci idempoten per tenant A dan B; data sintetis. Pengguna induknya diisi di sini karena
-- berkas ini berjalan sebelum login_logs.sql, sessions.sql, dan users.sql (urut nama); semuanya
-- memakai ON CONFLICT DO NOTHING.
INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000151a1', 'siswa-a',
     '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000151b1', 'siswa-b',
     '$argon2id$v=19$m=19456,t=2,p=1$c2ludGV0aXM$c2ludGV0aXNzaW50ZXRpc3NpbnRldGlzc2ludGV0aXM', 'siswa')
ON CONFLICT DO NOTHING;

INSERT INTO idempotency_keys (tenant_id, key, user_id, route, request_hash, response) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000240a1',
     '0193a000-0000-7000-8000-0000000151a1', 'POST /api/v1/admin/students/import',
     decode(repeat('aa', 32), 'hex'), '{"job_id": "0193a000-0000-7000-8000-0000000250a1"}'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000240b1',
     '0193a000-0000-7000-8000-0000000151b1', 'POST /api/v1/admin/students/import',
     decode(repeat('bb', 32), 'hex'), '{"job_id": "0193a000-0000-7000-8000-0000000250b1"}');
