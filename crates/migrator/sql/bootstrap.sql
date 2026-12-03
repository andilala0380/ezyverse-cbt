-- Bootstrap role database Ezyverse CBT (BE §5.1, Q-018).
--
-- Dijalankan oleh superuser di database aplikasi, sekali per instalasi; aman diulang dan
-- mengembalikan atribut role bila diubah manual:
--   psql -v ON_ERROR_STOP=1 -U postgres -d <database> -f crates/migrator/sql/bootstrap.sql
-- Password role login diisi terpisah oleh operator, tidak pernah di file ini:
--   ALTER ROLE ezcbt_migrator PASSWORD '...';  (juga ezcbt_app, ezcbt_platform, ezcbt_worker)

DO $$
DECLARE
    r text;
BEGIN
    FOREACH r IN ARRAY ARRAY['ezcbt_owner', 'ezcbt_migrator', 'ezcbt_app', 'ezcbt_platform', 'ezcbt_worker'] LOOP
        IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = r) THEN
            EXECUTE format('CREATE ROLE %I', r);
        END IF;
    END LOOP;
END
$$;

-- Tidak ada role aplikasi yang boleh melewati RLS atau mengelola role/database.
ALTER ROLE ezcbt_owner    NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE ezcbt_migrator LOGIN   NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE ezcbt_app      LOGIN   NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE ezcbt_platform LOGIN   NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE ezcbt_worker   LOGIN   NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;

-- Hanya ezcbt_migrator yang anggota ezcbt_owner. Setiap sesinya berjalan sebagai ezcbt_owner,
-- sehingga semua tabel (termasuk _sqlx_migrations dan DDL manual lewat psql) dimiliki ezcbt_owner.
-- Diperiksa dulu agar run ulang tidak memunculkan NOTICE/WARNING. Keanggotaan yang tidak sah
-- dicabut untuk setiap pemberi (grantor).
DO $$
DECLARE
    g record;
BEGIN
    IF NOT pg_has_role('ezcbt_migrator', 'ezcbt_owner', 'MEMBER') THEN
        GRANT ezcbt_owner TO ezcbt_migrator;
    END IF;
    FOR g IN
        SELECT pg_get_userbyid(m.member) AS member, pg_get_userbyid(m.grantor) AS grantor
        FROM pg_auth_members m
        WHERE m.roleid = 'ezcbt_owner'::regrole
          AND pg_get_userbyid(m.member) IN ('ezcbt_app', 'ezcbt_platform', 'ezcbt_worker')
    LOOP
        EXECUTE format('REVOKE ezcbt_owner FROM %I GRANTED BY %I', g.member, g.grantor);
    END LOOP;
END
$$;

ALTER ROLE ezcbt_migrator SET role = 'ezcbt_owner';

DO $$
BEGIN
    EXECUTE format('REVOKE ALL ON DATABASE %I FROM PUBLIC', current_database());
    EXECUTE format('GRANT CONNECT ON DATABASE %I TO ezcbt_migrator, ezcbt_app, ezcbt_platform, ezcbt_worker',
                   current_database());
END
$$;

-- Skema dimiliki ezcbt_owner. Role aplikasi hanya boleh memakai, tidak membuat objek.
-- Hak atas tabel diberikan eksplisit di setiap migrasi (Q-019).
ALTER SCHEMA public OWNER TO ezcbt_owner;
REVOKE ALL ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO ezcbt_app, ezcbt_platform, ezcbt_worker;
