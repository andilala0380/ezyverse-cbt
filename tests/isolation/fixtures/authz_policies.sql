-- Mode kebijakan ABAC-05 per tenant A dan B; data sintetis.
INSERT INTO authz_policies (tenant_id, policy_id, mode) VALUES
    ('0193a000-0000-7000-8000-0000000150a1', 'ABAC-05', 'shadow'),
    ('0193a000-0000-7000-8000-0000000150b1', 'ABAC-05', 'off');
