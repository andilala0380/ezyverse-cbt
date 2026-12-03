-- Seed dev: 2 tenant sintetis (Q-016). NPSN berawalan huruf T agar tidak sama dengan sekolah nyata.
-- DEK tiruan dengan dek_kek_version = 0 (Q-023); diganti F0-09. Aman diulang.
INSERT INTO tenants (id, slug, npsn, name, timezone, education_level, plan_id,
                     dek_wrapped, dek_kek_version)
VALUES
    ('0193a000-0000-7000-8000-00000000a001', 'sekolah-a', 'T0000001', 'SMA Contoh A',
     'Asia/Jakarta', 'sma', (SELECT id FROM plans WHERE code = 'pro'), decode(repeat('00', 60), 'hex'), 0),
    ('0193a000-0000-7000-8000-00000000b001', 'sekolah-b', 'T0000002', 'SMP Contoh B',
     'Asia/Makassar', 'smp', (SELECT id FROM plans WHERE code = 'starter'), decode(repeat('00', 60), 'hex'), 0)
ON CONFLICT (id) DO NOTHING;

INSERT INTO tenant_domains (host, tenant_id, kind)
VALUES
    ('sekolah-a.goschool.id', '0193a000-0000-7000-8000-00000000a001', 'subdomain'),
    ('sekolah-b.goschool.id', '0193a000-0000-7000-8000-00000000b001', 'subdomain')
ON CONFLICT (host) DO NOTHING;

-- Dijalankan superuser (make dev-seed), sehingga RLS tidak menghalangi.
INSERT INTO tenant_settings (tenant_id)
VALUES ('0193a000-0000-7000-8000-00000000a001'), ('0193a000-0000-7000-8000-00000000b001')
ON CONFLICT (tenant_id) DO NOTHING;
