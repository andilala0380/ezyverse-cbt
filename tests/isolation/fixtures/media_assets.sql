-- Satu media per tenant A dan B. Pengguna induknya diisi login_logs.sql yang berjalan lebih dulu
-- (urut nama). Data sintetis; objeknya tidak ada di object storage.
INSERT INTO media_assets (tenant_id, id, kind, content_type, ext, size_bytes, storage_key,
                          original_name, created_by) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000230a1', 'image',
     'image/png', 'png', 1024,
     'tenants/0193a000-0000-7000-8000-0000000150a1/media/0193a000-0000-7000-8000-0000000230a1.png',
     'gambar-a.png', '0193a000-0000-7000-8000-0000000151a1'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000230b1', 'audio',
     'audio/mpeg', 'mp3', 2048,
     'tenants/0193a000-0000-7000-8000-0000000150b1/media/0193a000-0000-7000-8000-0000000230b1.mp3',
     NULL, '0193a000-0000-7000-8000-0000000151b1');
