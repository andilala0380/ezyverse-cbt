-- Izin Pengawas di tenant A dan B (katalog izin disinkronkan sebelum fixture).
-- Peran induknya diisi di setiap berkas RBAC karena urutan nama berkas; semuanya memakai
-- ON CONFLICT DO NOTHING. Data sintetis.
INSERT INTO roles (tenant_id, id, key, name, is_system, is_locked) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000153a1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000154a1', 'proktor', 'Proktor', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000153b1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000154b1', 'proktor', 'Proktor', true, false)
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (tenant_id, role_id, permission_key) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000153a1', 'exams:monitor'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000153b1', 'exams:monitor')
ON CONFLICT DO NOTHING;
