-- Satu entri audit per tenant A dan B; data sintetis. Baris masuk partisi bulan berjalan yang dibuat
-- migrasi 0005.
INSERT INTO audit_logs (tenant_id, id, actor_kind, actor_id, action) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000153a1', 'user',
     '0193a000-0000-7000-8000-0000000151a1', 'auth:login'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000153b1', 'user',
     '0193a000-0000-7000-8000-0000000151b1', 'auth:login');
