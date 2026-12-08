-- Proktor mewarisi Pengawas di tenant A dan B.
-- Peran induknya diisi di setiap berkas RBAC karena urutan nama berkas; semuanya memakai
-- ON CONFLICT DO NOTHING. Data sintetis.
INSERT INTO roles (tenant_id, id, key, name, is_system, is_locked) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000153a1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000154a1', 'proktor', 'Proktor', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000153b1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000154b1', 'proktor', 'Proktor', true, false)
ON CONFLICT DO NOTHING;

INSERT INTO role_hierarchy (tenant_id, senior_id, junior_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000154a1', '0193a000-0000-7000-8000-0000000153a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000154b1', '0193a000-0000-7000-8000-0000000153b1')
ON CONFLICT DO NOTHING;
