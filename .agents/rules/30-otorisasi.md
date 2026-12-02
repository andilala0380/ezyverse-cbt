---
trigger: glob
description: Aturan otorisasi Ezyverse CBT — Symmetric RBAC, katalog izin, registri rute, kebijakan Cedar, tes otorisasi.
globs: "policies/**,crates/domain/src/authz/**,crates/infrastructure/src/cedar/**,crates/api/src/routes/**,tests/authz/**"
---

# Aturan otorisasi

Sumber lengkap: PRD bagian 3 dan `docs/ARCHITECTURE-BACKEND.md` §9. Untuk rute baru, pakai skill `rute-api`.

- Izin hanya dari `crates/domain/src/authz/catalog.rs`. Menambah izin, peran sistem, batasan, atau kebijakan hanya bila tugas TASKLIST menyebutnya.
- Setiap rute didaftarkan lewat registri dengan `.perm(perm::…)` atau `.public()`; `cargo xtask check-routes` harus lulus.
- Dilarang memeriksa nama peran secara langsung (`role == "admin"`). Selalu lewat port `Authorizer`.
- Pemeriksaan berbasis atribut sumber daya (kepemilikan, penugasan, jendela waktu) dilakukan use case setelah sumber daya dimuat.
- Kebijakan Cedar: `@id` sesuai ID PRD (misalnya `ABAC-05`), parameter dihitung di Rust dan dikirim sebagai konteks; Cedar tidak membaca jam. Validasi dengan `cargo xtask check-cedar`.
- Kebijakan ABAC-01 s.d. 04 selalu `enforce`. Kebijakan baru dimulai dari mode `shadow`.
- Setiap perubahan peran, hierarki, penugasan, batasan, kebijakan, atau `proctor_scope` menaikkan `tenants.authz_epoch` dalam transaksi yang sama.
- Gagal tertutup: galat evaluasi = tolak.
- Setiap rute punya tes izin positif dan negatif di `tests/authz`; batasan SSD/DSD/kardinalitas diuji termasuk kasus konkuren.
