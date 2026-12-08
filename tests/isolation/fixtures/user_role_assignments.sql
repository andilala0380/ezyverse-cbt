-- Penugasan Pengawas bercakupan tenant untuk pengguna A dan B. Peran dan pengguna induknya diisi di
-- setiap berkas yang membutuhkannya karena urutan nama berkas; semuanya memakai ON CONFLICT DO NOTHING.
-- Data sintetis.
INSERT INTO roles (tenant_id, id, key, name, is_system, is_locked) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000153a1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000154a1', 'proktor', 'Proktor', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000153b1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000154b1', 'proktor', 'Proktor', true, false)
ON CONFLICT DO NOTHING;

INSERT INTO users (tenant_id, id, username, password_hash, role) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000151a1', 'siswa-a', NULL, 'siswa'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000151b1', 'siswa-b', NULL, 'siswa')
ON CONFLICT DO NOTHING;

INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000155a1', '0193a000-0000-7000-8000-0000000151a1', '0193a000-0000-7000-8000-0000000153a1', 'tenant'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000155b1', '0193a000-0000-7000-8000-0000000151b1', '0193a000-0000-7000-8000-0000000153b1', 'tenant');
