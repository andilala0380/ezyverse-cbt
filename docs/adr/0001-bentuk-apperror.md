# ADR-0001 — Bentuk `AppError` dan kode galat tambahan

Tanggal: 2026-12-02
Tugas: F0-08
Mengubah: ARCHITECTURE-BACKEND.md §7.1 (bentuk `AppError`) dan §7.2 (dua kode baru)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §7.1 tidak bisa diimplementasikan apa adanya:

1. `Internal(anyhow::Error)` bertentangan dengan BE §3 ("`anyhow` hanya di `bins/` dan `xtask`"), karena `AppError` dipakai lapisan `application`.
2. Status 500 (`Internal`) dan 410 (`Gone`) tidak punya kode di §7.2, padahal amplop galat selalu membawa `code`.
3. Kode 403 untuk status akun/tenant (`account_locked`, `tenant_suspended`, …) dan kode 422 khusus (`token_invalid`, `missing_answer_key`, `duplicate_options`) tidak punya tempat di variant mana pun.
4. `DenyReason`, `ConflictCode`, dan `FieldError` dipakai tetapi tidak didefinisikan.

## Keputusan

Variant §7.1 dipertahankan; setiap variant membawa enum kodenya sendiri sehingga variant (penentu status HTTP) dan kode tidak bisa tertukar (opsi b, Q-011):

```rust
pub enum AppError {
    Validation { code: ValidationCode, fields: Vec<FieldError>, details: Value }, // 422
    NotFound { entity: &'static str },                       // 404 not_found, details.entity
    Forbidden { reason: DenyReason, details: Value },        // 403
    Conflict { code: ConflictCode, details: Value },         // 409
    RateLimited { code: RateLimitCode, retry_after: u32 },   // 429, header Retry-After
    Unauthorized { code: UnauthorizedCode },                 // 401
    Gone,                                                    // 410 tenant_terminated
    Internal(Box<dyn std::error::Error + Send + Sync>),     // 500 internal_error, detail hanya di log
}
```

| Enum | Kode |
| --- | --- |
| `ValidationCode` | `validation_failed`, `token_invalid`, `missing_answer_key`, `duplicate_options` |
| `DenyReason` | `forbidden`, `tenant_suspended`, `account_locked`, `account_blocked_violation`, `account_in_use`, `device_approval_pending`, `login_reset_pending`, `login_reset_unavailable`, `device_request_rejected`, `mfa_required` |
| `ConflictCode` | `constraint_violation`, `exam_not_open`, `time_over`, `invalid_transition`, `no_time_left`, `package_locked`, `duplicates`, `idempotency_conflict` |
| `RateLimitCode` | `token_rate_limited`, `quota_exceeded` |
| `UnauthorizedCode` | `tenant_mismatch`, `token_expired`, `session_revoked`, `invalid_credentials` |

- `FieldError { field: String, code: String }`, dikirim sebagai `details.fields` (FE §17).
- Kode baru di katalog §7.2: `internal_error` (500) dan `tenant_terminated` (410, BE §5.2 langkah 7).
- `ErrorCode` adalah daftar datar semua kode (termasuk `stale_write`) untuk katalog pesan `id`/`en` (Q-010).
- `AppError` berada di `crates/shared` (`shared::error`); amplop HTTP, status, pesan, dan pemilihan bahasa di `crates/api` (`api::error`).

## Alternatif

- (a) Satu variant `Known { code: ErrorCode, details, retry_after }` ditambah `Internal`, status HTTP ditentukan kode. Lebih sedikit tipe, tetapi menjauh dari bentuk §7.1. Tidak dipilih pemilik produk.
- Tetap memakai `anyhow` di `Internal` dengan pengecualian BE §3. Tidak dipilih: menambah dependensi framework galat ke lapisan inti.

## Konsekuensi

- Kode galat baru tetap harus lewat perubahan BE §7.2/ADR, lalu ditambahkan ke `ErrorCode`, enum variant-nya, dan katalog pesan; `match` lengkap membuat kompilasi gagal bila salah satu terlewat.
- Frontend (F0-23) menambahkan kunci `errors.internal_error` dan `errors.tenant_terminated` selain kode §7.2.
- BE §7.1/§7.2 belum ditulis ulang; ADR ini yang berlaku (AGENT.md §1.1) sampai dokumen diperbarui lewat perubahan kontrak.

## Status

Accepted — disetujui pemilik produk pada 2026-12-02 (Q-011, opsi b beserta rinciannya).
