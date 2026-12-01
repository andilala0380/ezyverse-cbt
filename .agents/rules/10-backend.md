---
trigger: glob
description: Aturan backend Rust/Axum Ezyverse CBT — lapisan Clean Architecture, isolasi tenant, galat, waktu ujian, realtime.
globs: "crates/**,bins/**,xtask/**,tests/**,Cargo.toml"
---

# Aturan backend (ringkasan wajib)

Sumber lengkap: `docs/ARCHITECTURE-BACKEND.md`. Baca bagian yang dirujuk sebelum mengubah file terkait.

## Lapisan (BE §2)

- `domain` tanpa I/O: tidak boleh mengimpor `sqlx`, `axum`, `tokio`, `fred`.
- `application` hanya bergantung pada `domain`; port didefinisikan sebagai trait.
- Handler di `api` tipis: ekstrak → validasi DTO → use case → DTO respons.
- Jalankan `cargo xtask check-layers` setelah menambah dependensi crate.

## Isolasi tenant (BE §5)

- Semua akses data tenant lewat `TenantTx`. `PgPool` tidak boleh muncul di `api` atau `application`.
- Tenant selalu dari host + token, tidak pernah dari body, query, atau path.
- Repository tetap menyertakan `tenant_id` di `WHERE` walaupun RLS aktif.
- Kunci Dragonfly berprefix `t:{tenant_id}:`; kunci object storage berprefix `tenants/{tenant_id}/`.

## Galat (BE §7)

- Gunakan `AppError`. Kode galat hanya dari tabel BE §7.2; kode baru = pertanyaan di `docs/QUESTIONS.md`.
- Tidak ada `unwrap()`, `expect()`, `panic!` di kode non-tes.

## Ujian (BE §13)

- Semua perhitungan waktu lewat `domain::exam_time` dan port `Clock`; jangan memanggil `SystemTime::now()` atau `OffsetDateTime::now_utc()` di luar adapter `Clock`.
- Simpan jawaban memakai versi monoton; submit mengunci baris peserta `FOR UPDATE`.
- DTO siswa berada di `api::student::dto` dan tidak boleh memuat `is_correct`, kunci pasangan, atau token ujian.
- Aturan penilaian dan waktu **diporting dari v1.6**, bukan dirancang ulang.

## Realtime (BE §11)

- Event hanya lewat `TenantTx::emit` dan dikirim setelah commit.
- Nama event dan bentuk `data` mengikuti katalog PRD 7.3 dan `crates/api/src/ws/events.rs`.

## Pemeriksaan sebelum menyerahkan

`cargo fmt --check` · `cargo clippy --all-targets -- -D warnings` · `cargo test` · `cargo sqlx prepare --check` · `cargo xtask check-layers` · `cargo xtask check-routes`
