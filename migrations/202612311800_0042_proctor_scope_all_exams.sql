-- F2-09.1: nilai proctor_scope mengikuti PRD 3.3, `all_exams` atau `assigned_only` (ADR-0034).
ALTER TABLE tenant_settings DROP CONSTRAINT tenant_settings_proctor_scope_check;
ALTER TABLE tenant_settings ALTER COLUMN proctor_scope SET DEFAULT 'all_exams';

-- Kebijakan RLS tabel ini hanya untuk ezcbt_app, sehingga pemiliknya pun tidak melihat baris mana pun
-- selama FORCE berlaku. Dilepas hanya di dalam transaksi migrasi ini.
ALTER TABLE tenant_settings NO FORCE ROW LEVEL SECURITY;
UPDATE tenant_settings SET proctor_scope = 'all_exams' WHERE proctor_scope = 'all';
ALTER TABLE tenant_settings FORCE ROW LEVEL SECURITY;

ALTER TABLE tenant_settings ADD CONSTRAINT tenant_settings_proctor_scope_check
    CHECK (proctor_scope IN ('all_exams', 'assigned_only'));
