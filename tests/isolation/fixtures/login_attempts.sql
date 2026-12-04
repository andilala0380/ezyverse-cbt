-- Satu username yang pernah gagal login per tenant A dan B; data sintetis.
INSERT INTO login_attempts (tenant_id, username, failures, first_failed_at) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', 'siswa-a', 1, now()),
    ('0193a000-0000-7000-8000-0000000150b1', 'siswa-b', 1, now());
