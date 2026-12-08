-- SSD Pengawas ↔ Proktor di tenant A dan B.
-- Peran induknya diisi di setiap berkas RBAC karena urutan nama berkas; semuanya memakai
-- ON CONFLICT DO NOTHING. Data sintetis.
INSERT INTO roles (tenant_id, id, key, name, is_system, is_locked) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000153a1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000154a1', 'proktor', 'Proktor', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000153b1', 'pengawas', 'Pengawas', true, false),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000154b1', 'proktor', 'Proktor', true, false)
ON CONFLICT DO NOTHING;

INSERT INTO sod_constraints (tenant_id, id, kind, role_ids, max_count) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000156a1', 'ssd',
     ARRAY['0193a000-0000-7000-8000-0000000153a1', '0193a000-0000-7000-8000-0000000154a1']::uuid[], 1),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000156b1', 'ssd',
     ARRAY['0193a000-0000-7000-8000-0000000153b1', '0193a000-0000-7000-8000-0000000154b1']::uuid[], 1);
