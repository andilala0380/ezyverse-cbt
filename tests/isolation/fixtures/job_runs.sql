-- Satu job import per tenant A dan B. Pengguna induknya diisi idempotency_keys.sql yang berjalan
-- lebih dulu (urut nama). Data sintetis; baris jobs-nya tidak dibuat.
INSERT INTO job_runs (tenant_id, id, kind, created_by, status, total, processed, failed, errors) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000250a1',
     'import_students', '0193a000-0000-7000-8000-0000000151a1', 'succeeded', 2, 2, 1,
     '[{"row": 3, "field": "kelas", "code": "invalid"}]'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000250b1',
     'import_students', '0193a000-0000-7000-8000-0000000151b1', 'queued', 5, 0, 0, '[]');
