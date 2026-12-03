-- Tenant A dan B untuk suite isolasi. Data sintetis (NPSN berawalan T). Dijalankan superuser.
INSERT INTO tenants (id, slug, npsn, name, timezone, education_level, plan_id,
                     dek_wrapped, dek_kek_version)
VALUES
    ('0193a000-0000-7000-8000-0000000150a1', 'isolasi-a', 'T0000901', 'Sekolah Isolasi A',
     'Asia/Jakarta', 'sma', (SELECT id FROM plans WHERE code = 'starter'), decode(repeat('00', 60), 'hex'), 0),
    ('0193a000-0000-7000-8000-0000000150b1', 'isolasi-b', 'T0000902', 'Sekolah Isolasi B',
     'Asia/Makassar', 'smp', (SELECT id FROM plans WHERE code = 'starter'), decode(repeat('00', 60), 'hex'), 0);
