-- Satu divergensi mode shadow per tenant A dan B; data sintetis. Baris masuk partisi bulan berjalan
-- yang dibuat migrasi 0008.
INSERT INTO authz_divergences (tenant_id, id, user_id, session_id, action, resource_type,
                               resource_id, enforce_decision, shadow_decision, policy_ids) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000156a1',
     '0193a000-0000-7000-8000-0000000151a1', '0193a000-0000-7000-8000-0000000152a1',
     'exams:update', 'Exam', NULL, 'allow', 'deny', '{ABAC-05}'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000156b1',
     '0193a000-0000-7000-8000-0000000151b1', '0193a000-0000-7000-8000-0000000152b1',
     'exams:update', 'Exam', NULL, 'allow', 'deny', '{ABAC-05}');
