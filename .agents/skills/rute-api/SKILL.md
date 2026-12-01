---
name: rute-api
description: Gunakan saat menambah atau mengubah endpoint REST di Ezyverse CBT (Axum). Memastikan rute terdaftar dengan izin, DTO tervalidasi dan terdokumentasi OpenAPI, otorisasi atribut di use case, serta tes otorisasi, isolasi, dan kontrak.
---

# Skill: rute API baru

Rujukan: PRD bagian 9, `docs/ARCHITECTURE-BACKEND.md` §6, §7, §9.9, §18; `docs/ARCHITECTURE-FRONTEND.md` §7.

## Langkah

1. **Pastikan rute tercantum** di PRD bagian 9 atau tugas TASKLIST (method, path, izin). Bila tidak, jalankan `/tanya`.
2. **Registri rute** di `crates/api/src/routes/`:

```rust
.add(post("/admin/exams/{id}/extend-time")
    .perm(perm::PARTICIPANTS_EXTEND_TIME)
    .handler(extend_time))
```

   Rute publik memakai `.public()` dan wajib disebut publik di dokumen.
3. **DTO** di modul `api` yang sesuai: `#[derive(Deserialize, Validate, ToSchema)]` untuk request, `#[derive(Serialize, ToSchema)]` untuk respons. Rute siswa memakai `api::student::dto` saja.
4. **Handler** tipis: ekstrak `TenantCtx`, `Principal`, DTO, `IdempotencyKey` (bila rute idempoten), panggil use case, petakan hasil.
5. **Use case** memuat sumber daya lalu memanggil `Authorizer::authorize(principal, action, resource)` untuk pemeriksaan atribut (kepemilikan, penugasan, jendela waktu). Event lewat `tx.emit(...)`.
6. **Galat**: hanya kode di BE §7.2. Aksi massal mengembalikan `{processed, skipped: [{id, reason}]}`.
7. **Tes**:
   - `tests/authz`: setiap peran di matriks PRD 3.2 → status yang diharapkan (minimal satu positif, satu negatif).
   - `tests/isolation`: akses sumber daya tenant lain → 404/403; token tenant A di host B → 401.
   - `tests/api_contract`: respons sesuai OpenAPI; untuk rute siswa, pastikan tidak ada kunci jawaban atau token ujian.
8. Jalankan `cargo xtask gen-openapi`, lalu `pnpm --dir frontend gen:api`, dan commit keduanya.
9. Jalankan `cargo xtask check-routes`.
