-- Satu log keputusan per tenant A dan B; data sintetis. Baris masuk partisi bulan berjalan yang
-- dibuat migrasi 0008.
INSERT INTO authz_decision_logs (tenant_id, id, user_id, session_id, active_role_ids, action,
                                 resource_type, resource_id, decision, rbac_granted, policy_ids, mode) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', '0193a000-0000-7000-8000-0000000155a1',
     '0193a000-0000-7000-8000-0000000151a1', '0193a000-0000-7000-8000-0000000152a1', '{}',
     'exams:delete', 'Exam', NULL, 'deny', false, '{}', 'enforce'),
    ('0193a000-0000-7000-8000-0000000150b1', '0193a000-0000-7000-8000-0000000155b1',
     '0193a000-0000-7000-8000-0000000151b1', '0193a000-0000-7000-8000-0000000152b1', '{}',
     'exams:delete', 'Exam', NULL, 'deny', false, '{}', 'enforce');
