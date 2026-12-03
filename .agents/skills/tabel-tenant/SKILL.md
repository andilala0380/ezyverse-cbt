---
name: tabel-tenant
description: Gunakan saat membuat tabel PostgreSQL baru yang menyimpan data milik satu sekolah (tenant) di Ezyverse CBT. Menghasilkan migrasi dengan RLS, repository lewat TenantTx, dan pendaftaran ke suite uji isolasi.
---

# Skill: tabel tenant baru

Rujukan: `docs/ARCHITECTURE-BACKEND.md` §5.3, §5.4, §5.8, §10.

## Langkah

1. **Pastikan tabel memang disebut tugas.** Nama tabel dan kolom harus berasal dari PRD bagian 8, BE, atau tugas TASKLIST. Bila tidak ada, jalankan `/tanya`.
2. **Migrasi** `migrations/<YYYYMMDDHHMM>_<urut>_<nama>.sql`:

```sql
CREATE TABLE <nama> (
    tenant_id  uuid        NOT NULL REFERENCES tenants(id),
    id         uuid        NOT NULL,
    -- kolom lain sesuai dokumen
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id)
    -- FOREIGN KEY (tenant_id, <kolom>_id) REFERENCES <induk> (tenant_id, id)
);

CREATE INDEX <nama>_tenant_<kolom>_idx ON <nama> (tenant_id, <kolom>);

ALTER TABLE <nama> ENABLE ROW LEVEL SECURITY;
ALTER TABLE <nama> FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON <nama>
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON <nama> TO ezcbt_app;
```

   - Tabel yang bisa dihapus pengguna: tambah `deleted_at timestamptz` dan indeks unik `WHERE deleted_at IS NULL`.
   - Tabel log atau bervolume besar: cek daftar partisi BE §10.4; bila termasuk, gunakan `PARTITION BY RANGE (created_at)` dan sertakan `created_at` di primary key.
3. **Repository** di `crates/infrastructure/src/postgres/<modul>.rs`:
   - Semua method menerima `&mut TenantTx` dan `TenantId`.
   - Setiap `WHERE` menyertakan `tenant_id = $1`.
   - Pakai `sqlx::query_as!`.
4. **Port** di `crates/application` bila use case membutuhkan akses baru.
5. **Suite isolasi:** tambahkan `tests/isolation/fixtures/<nama>.sql` berisi baris untuk tenant A dan B (ID dari `tests/isolation/tenants.sql`), lalu jalankan `cargo xtask isolation-list` (harus OK) dan `cargo test -p isolation`.
6. **Tes repository** dengan testcontainers: baca dan tulis normal, plus kasus tanpa `set_config` yang harus mengembalikan 0 baris.
7. Jalankan `cargo sqlx prepare --workspace` dan commit `.sqlx/`.

## Larangan

- Primary key atau foreign key tanpa `tenant_id`.
- Kebijakan RLS tanpa `NULLIF(..., '')`.
- Memberi hak ke role selain `ezcbt_app` tanpa disebut BE §5.1 / §5.5.
