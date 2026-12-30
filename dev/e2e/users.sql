-- Akun sintetis untuk E2E Playwright frontend (F0-24) di tenant sekolah-a. Dijalankan superuser
-- lewat dev/e2e-users.sh dengan variabel psql `hash` = hash argon2id dari DEV_USER_PASSWORD
-- (`ezcbt-migrator dev-password-hash`). Aman dijalankan ulang; password ikut diperbarui.
--
-- - e2e-siswa: peran siswa, untuk login, force_logout, dan ujian.
-- - e2e-siswa-b: peran siswa di kelas sendiri, untuk account_in_use dan permintaan perangkat (F2-05.1);
--   perangkat e2e-siswa terkunci selama ujiannya berjalan (F2-11.1).
-- - e2e-staf: dua peran kustom yang dibatasi DSD (paling banyak satu aktif), untuk ganti peran.
-- - e2e-admin: peran akun admin_sekolah (access:manage, access:review), untuk Kontrol Akses (F0-25).
--   Penugasan peran sistemnya dibuat seed-system-roles dari users.role.
-- - e2e-guru: peran guru saja (tanpa users:view), untuk berbagi paket ke e2e-staf (F1-15.6).
-- - e2e-pengawas: peran pengawas, untuk detail jawaban tanpa kunci (F2-02.4).

INSERT INTO users (tenant_id, id, username, password_hash, role)
VALUES
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e011', 'e2e-siswa', :'hash', 'siswa'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e012', 'e2e-staf', :'hash', 'guru'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e013', 'e2e-admin', :'hash', 'admin_sekolah'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e014', 'e2e-guru', :'hash', 'guru'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e015', 'e2e-siswa-b', :'hash', 'siswa'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e016', 'e2e-pengawas', :'hash', 'pengawas')
ON CONFLICT (tenant_id, username) DO UPDATE SET password_hash = EXCLUDED.password_hash, status = 'active';

INSERT INTO roles (tenant_id, id, key, name)
VALUES
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e021', 'e2e_peran_a', 'E2E Peran A'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e022', 'e2e_peran_b', 'E2E Peran B')
ON CONFLICT DO NOTHING;

INSERT INTO role_closure (tenant_id, ancestor_id, descendant_id, depth)
VALUES
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e021', '0193a000-0000-7000-8000-000000e2e021', 0),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e022', '0193a000-0000-7000-8000-000000e2e022', 0)
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (tenant_id, role_id, permission_key)
VALUES
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e021', 'master:view'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e022', 'exams:view')
ON CONFLICT DO NOTHING;

INSERT INTO user_role_assignments (tenant_id, id, user_id, role_id, scope_type)
VALUES
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e031',
     '0193a000-0000-7000-8000-000000e2e012', '0193a000-0000-7000-8000-000000e2e021', 'tenant'),
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e032',
     '0193a000-0000-7000-8000-000000e2e012', '0193a000-0000-7000-8000-000000e2e022', 'tenant')
ON CONFLICT DO NOTHING;

INSERT INTO sod_constraints (tenant_id, id, kind, role_ids, max_count)
VALUES
    ('0193a000-0000-7000-8000-00000000a001', '0193a000-0000-7000-8000-000000e2e041', 'dsd',
     ARRAY['0193a000-0000-7000-8000-000000e2e021', '0193a000-0000-7000-8000-000000e2e022']::uuid[], 1)
ON CONFLICT DO NOTHING;
