-- Satu profil per tenant A dan B; logo A dari media_assets.sql, yang berjalan lebih dulu (urut nama).
-- Data sintetis.
INSERT INTO school_profiles (tenant_id, name, city, principal_name, logo_asset_id) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', 'Sekolah Sintetis A', 'Kota A', 'Kepala Sintetis A',
     '0193a000-0000-7000-8000-0000000230a1'),
    ('0193a000-0000-7000-8000-0000000150b1', NULL, 'Kota B', 'Kepala Sintetis B', NULL);
