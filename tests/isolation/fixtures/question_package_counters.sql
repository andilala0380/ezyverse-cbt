-- Penghitung nomor paket soal untuk tenant A dan B; prefiks sama di kedua tenant karena nomor
-- dihitung per tenant. Data sintetis.
INSERT INTO question_package_counters (tenant_id, prefix, last_number) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', 'BING-X-PSAT', 3),
    ('0193a000-0000-7000-8000-0000000150b1', 'BING-X-PSAT', 1);
