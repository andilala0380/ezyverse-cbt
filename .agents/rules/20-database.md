---
trigger: glob
description: Aturan migrasi PostgreSQL Ezyverse CBT — templat RLS, kunci komposit, expand-contract, partisi, sqlx offline.
globs: "migrations/**,crates/infrastructure/src/postgres/**,.sqlx/**"
---

# Aturan database dan migrasi

Sumber lengkap: `docs/ARCHITECTURE-BACKEND.md` §5.1–5.8 dan §10. Untuk membuat tabel tenant baru, pakai skill `tabel-tenant`.

## Wajib untuk setiap tabel tenant

- Kolom `tenant_id uuid NOT NULL REFERENCES tenants(id)`.
- Primary key dan setiap foreign key **komposit** dengan `tenant_id`.
- `ENABLE ROW LEVEL SECURITY` dan `FORCE ROW LEVEL SECURITY`.
- Kebijakan `tenant_isolation` `TO ezcbt_app` memakai `NULLIF(current_setting('app.tenant_id', true), '')::uuid` di `USING` dan `WITH CHECK`.
- Indeks diawali `tenant_id`.
- Tabel ditambahkan ke suite `tests/isolation`; `cargo xtask isolation-list` harus kosong.

## Migrasi

- Nama file: `YYYYMMDDHHMM_<urut>_<deskripsi>.sql`. Migrasi yang sudah di-merge tidak boleh diubah.
- Pola expand–contract (BE §10.3): dilarang rename kolom, ubah tipe kolom, atau `NOT NULL` tanpa bawaan pada tabel besar dalam satu rilis.
- Hanya role `ezcbt_migrator` yang menjalankan DDL. Jangan membuat role dengan `BYPASSRLS`.
- Tabel `answers`, `exam_violations`, `exam_focus_indicators`, `audit_logs`, `login_logs`, `authz_decision_logs`, `authz_divergences` dipartisi per bulan (BE §10.4).

## Query

- `sqlx::query!` / `query_as!` saja; jalankan `cargo sqlx prepare` dan commit `.sqlx/`.
- Tidak ada `SET` tingkat sesi, `LISTEN/NOTIFY`, atau advisory lock non-transaksi (PgBouncer mode transaksi, BE §5.6).
- Tes repository memakai PostgreSQL nyata lewat testcontainers, bukan mock.
