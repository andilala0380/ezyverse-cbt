-- Identitas (PRD 8, BE §8.1–8.3, §8.5, §5.7). Kolom dikunci lewat persetujuan rencana F0-10
-- (Q-028). Ketiga tabel adalah tabel tenant dengan templat RLS BE §5.3.

-- Akun pengguna sekolah. Username unik per tenant dan dicocokkan persis.
CREATE TABLE users (
    tenant_id      uuid NOT NULL REFERENCES tenants (id),
    id             uuid NOT NULL,
    username       text NOT NULL CHECK (username <> ''),
    -- argon2id, atau bcrypt asal v1.6 yang di-rehash saat login berhasil (BE §8.1).
    -- NULL = tidak bisa login dengan password (disiapkan untuk OIDC, BE §5.7).
    password_hash  text,
    -- Peran v1.x dipertahankan di samping user_role_assignments (Q-028, Q-037).
    role           text NOT NULL CHECK (role IN ('admin_sekolah', 'operator', 'koordinator_kurikulum',
                                                 'guru', 'proktor', 'pengawas', 'siswa')),
    -- Q-029: inactive → invalid_credentials, blocked_violation → account_blocked_violation.
    status         text NOT NULL DEFAULT 'active'
                        CHECK (status IN ('active', 'inactive', 'blocked_violation')),
    idp_issuer     text,
    idp_subject    text,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT users_username_key UNIQUE (tenant_id, username),
    CONSTRAINT users_idp_key UNIQUE (tenant_id, idp_issuer, idp_subject),
    CHECK ((idp_issuer IS NULL) = (idp_subject IS NULL))
);

ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE users FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON users
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Sesi login (BE §8.3). Refresh token dirotasi; hanya HMAC-nya yang disimpan.
CREATE TABLE sessions (
    tenant_id           uuid NOT NULL REFERENCES tenants (id),
    id                  uuid NOT NULL,
    user_id             uuid NOT NULL,
    refresh_token_hash  text NOT NULL,
    -- PRD 8 (AUTH-08); dipakai SessionRegistry di F0-11.
    device_id           text,
    device_label        text,
    created_at          timestamptz NOT NULL DEFAULT now(),
    refreshed_at        timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz NOT NULL,
    revoked_at          timestamptz,
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id)
);
CREATE INDEX sessions_user_idx ON sessions (tenant_id, user_id);

ALTER TABLE sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE sessions FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON sessions
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Cadangan rate limit login saat Dragonfly tidak tersedia (BE §8.5, Q-038). Satu baris per
-- username yang dicoba, termasuk username yang tidak ada.
CREATE TABLE login_attempts (
    tenant_id        uuid NOT NULL REFERENCES tenants (id),
    username         text NOT NULL,
    failures         integer NOT NULL CHECK (failures >= 1),
    first_failed_at  timestamptz NOT NULL,
    locked_until     timestamptz,
    PRIMARY KEY (tenant_id, username)
);

ALTER TABLE login_attempts ENABLE ROW LEVEL SECURITY;
ALTER TABLE login_attempts FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON login_attempts
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hak akses (BE §5.1, Q-019). Pembuatan akun (INSERT users) ditambahkan tugas pengelolaan pengguna.
GRANT SELECT, UPDATE ON users TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE ON sessions TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON login_attempts TO ezcbt_app;
