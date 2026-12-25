-- F1-03.1: guru dan staf (PRD MST-08, SET-05, 8; Q-109 a, Q-142 a). Akun loginnya baris `users`
-- selain peran `siswa`; `staff_profiles` menyimpan datanya, satu baris per akun. Akun staf tanpa
-- profil (misalnya admin pertama) tetap sah dan tampil tanpa nama.
--
-- Hapus hanya soft delete; akun `users`-nya dinonaktifkan dan username tetap terpakai (Q-114).

CREATE TABLE staff_profiles (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    user_id     uuid        NOT NULL,
    name        text        NOT NULL CONSTRAINT staff_profiles_name_check
                                CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 100),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz,
    PRIMARY KEY (tenant_id, user_id),
    CONSTRAINT staff_profiles_user_fkey FOREIGN KEY (tenant_id, user_id)
        REFERENCES users (tenant_id, id)
);

ALTER TABLE staff_profiles ENABLE ROW LEVEL SECURITY;
ALTER TABLE staff_profiles FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON staff_profiles
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON staff_profiles TO ezcbt_app;

-- Admin utama (SET-05): akun yang dibuat saat provisioning, paling banyak satu per tenant. Diisi
-- seed peran sistem (provisioning dan `ezcbt-migrator seed-system-roles`), bukan di sini: migrator
-- tunduk RLS dan tidak punya kebijakan atas `users` (Q-057).
ALTER TABLE users ADD COLUMN is_primary boolean NOT NULL DEFAULT false
    CONSTRAINT users_primary_check CHECK (NOT is_primary OR role = 'admin_sekolah');
CREATE UNIQUE INDEX users_primary_key ON users (tenant_id) WHERE is_primary;
