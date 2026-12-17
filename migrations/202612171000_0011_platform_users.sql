-- Pengguna platform, sesinya, dan sesi impersonasi (F0-18; PRD 3.2, 3.4, PLT-04; BE §5.5, §8.3;
-- Q-021, Q-099, Q-101, Q-103). Tabel platform tanpa RLS (BE §5.5), diakses role ezcbt_platform.

-- Super Admin Platform dan Support Platform (PRD 3.2). Peran platform tidak pernah ada di roles
-- tenant (BE §9.2). Penguncian login (Q-099, AUTH-02): failed_login_count dihitung ulang dari 0
-- setelah login berhasil, setelah kunci berakhir, atau bila kegagalan terakhir
-- (last_failed_login_at) di luar jendela 15 menit.
CREATE TABLE platform_users (
    id                  uuid PRIMARY KEY,
    username            text NOT NULL CONSTRAINT platform_users_username_key UNIQUE
                             CHECK (username <> ''),
    password_hash       text NOT NULL,
    role                text NOT NULL CHECK (role IN ('super_admin_platform', 'support_platform')),
    status              text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    failed_login_count  smallint NOT NULL DEFAULT 0 CHECK (failed_login_count >= 0),
    last_failed_login_at timestamptz,
    locked_until        timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);

-- Sesi login konsol platform (Q-099): seperti sessions tenant, tanpa tenant dan perangkat.
CREATE TABLE platform_sessions (
    id                  uuid PRIMARY KEY,
    platform_user_id    uuid NOT NULL REFERENCES platform_users (id),
    refresh_token_hash  text NOT NULL,
    created_at          timestamptz NOT NULL DEFAULT now(),
    refreshed_at        timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz NOT NULL,
    revoked_at          timestamptz
);
CREATE INDEX platform_sessions_user_idx ON platform_sessions (platform_user_id);

-- Impersonasi berizin (PLT-04, Q-101): alasan wajib, berakhir tepat 60 menit setelah mulai.
CREATE TABLE impersonation_sessions (
    id                uuid PRIMARY KEY,
    platform_user_id  uuid NOT NULL REFERENCES platform_users (id),
    tenant_id         uuid NOT NULL REFERENCES tenants (id),
    reason            text NOT NULL CHECK (btrim(reason) <> ''),
    started_at        timestamptz NOT NULL DEFAULT now(),
    ends_at           timestamptz NOT NULL,
    ip                inet,
    CHECK (ends_at = started_at + interval '60 minutes')
);
CREATE INDEX impersonation_sessions_tenant_idx ON impersonation_sessions (tenant_id, started_at);
CREATE INDEX impersonation_sessions_user_idx ON impersonation_sessions (platform_user_id);

-- FK yang dijanjikan migrasi 0005.
ALTER TABLE platform_audit_logs
    ADD CONSTRAINT platform_audit_logs_actor_fkey
        FOREIGN KEY (actor_platform_user_id) REFERENCES platform_users (id),
    ADD CONSTRAINT platform_audit_logs_impersonation_fkey
        FOREIGN KEY (impersonation_session_id) REFERENCES impersonation_sessions (id);
ALTER TABLE audit_logs
    ADD CONSTRAINT audit_logs_impersonation_fkey
        FOREIGN KEY (impersonation_session_id) REFERENCES impersonation_sessions (id);

-- Hak akses (BE §5.1). DELETE pada tenants dan tenant_domains hanya untuk membatalkan provisioning
-- yang gagal di tahap tenant (Q-102). INSERT users untuk admin pertama tenant baru (Q-102).
GRANT SELECT, INSERT, UPDATE ON platform_users, platform_sessions TO ezcbt_platform;
GRANT SELECT, INSERT ON impersonation_sessions TO ezcbt_platform;
GRANT DELETE ON tenants, tenant_domains TO ezcbt_platform;
GRANT INSERT ON users TO ezcbt_app;
