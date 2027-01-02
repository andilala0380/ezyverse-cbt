# TASKLIST.md — Ezyverse CBT v2.0

Versi dokumen: 1.0 · 30 Nov 2026
Aturan pemakaian: AGENT.md §3. Status yang sah: `READY`, `WAITING`, `IN_PROGRESS`, `BLOCKED`, `REVIEW`, `DONE`.
Rujukan: PRD (bagian dan ID requirement), ARCHITECTURE-BACKEND.md (`BE §`), ARCHITECTURE-FRONTEND.md (`FE §`).

Fase 0 dan spike dirinci per tugas. Fase 1–4 ditulis per epic; setiap epic dipecah menjadi tugas rinci (format yang sama dengan Fase 0) pada akhir fase sebelumnya, sebelum gerbangnya ditutup.

---

## 0. Ringkasan fase dan gerbang

| Fase | Isi | Durasi usulan | Gerbang keluar |
| --- | --- | --- | --- |
| Spike | S-01 s.d. S-07 | 1–2 minggu, paralel dengan awal F0 | Semua ADR spike `Accepted` sebelum tugas yang bergantung dimulai |
| F0 Fondasi platform | Tenancy, RLS, autentikasi, perangkat, RBAC simetris (Tahap A), WS dasar, fondasi frontend | 6 minggu | **G0:** uji isolasi lintas tenant lulus 100%; setiap rute punya tes izin positif dan negatif |
| F1 Inti ujian | Data master, bank soal, ujian, halaman siswa offline, anti-cheat | 8 minggu | **G1:** uji beban 10.000 peserta simulasi memenuhi PRD 10.1 |
| F2 Pengawasan realtime | Live Monitoring, aksi pengawas, perangkat, notifikasi, laporan, ABAC Tahap B | 6 minggu | **G2:** checklist paritas PRD 6.7–6.9 lulus |
| F3 Hasil dan administrasi | Penilaian, esai + AI, analitik, cetak, Remedial/Susulan, pengaturan | 5 minggu | **G3:** paritas v1.6 100% di staging |
| F4 Migrasi dan pilot | ETL v1.6, pendaftaran mandiri, kuota, infrastruktur produksi, pentest, pilot | 5 minggu | **GA:** pilot tanpa insiden data, pentest tanpa temuan kritis |

**Pengecualian G1** (pemilik produk, 2026-12-29): server uji beban belum ada (Q-005), sehingga Fase 2 boleh dimulai sebelum G1 lulus. S-03 dan F1-16.1 tetap wajib selesai sebelum rilis ke sekolah.

---

## 1. Pertanyaan terbuka awal

Salin ke `docs/QUESTIONS.md` saat F0-01. Tugas yang bergantung berstatus `BLOCKED` sampai terjawab.

| ID | Pertanyaan | Memblokir |
| --- | --- | --- |
| Q-001 | Apakah tambahan waktu (Tambah Waktu, Buka Kembali dengan waktu) juga memperpanjang batas jendela sesi, atau hanya durasi peserta? Sampai dijawab, perilaku v1.6 dipertahankan lewat porting. | F1-09 (finalisasi) |
| Q-002 | Host konsol platform (`PLATFORM_CONSOLE_HOST`), misalnya `admin.goschool.id`? | F0-18, F0-25 |
| Q-003 | Penyedia email (SMTP) untuk verifikasi pendaftaran mandiri dan notifikasi admin? | F4-02 |
| Q-004 | Lokasi repositori kode v1.6 dan izin baca untuk agen. Dibutuhkan untuk porting aturan waktu, penilaian, parser DOCX, renderer Markdown, dan `useQuestionZoom`. | F1-06, F1-09, F1-12, F1-13 |
| Q-005 | Spesifikasi perangkat keras yang tersedia untuk uji beban S-03 dan produksi (jumlah host, CPU, RAM, disk). | S-03, F4-06 |
| Q-006 | Konfirmasi peran baru *Koordinator Kurikulum* (PRD 3.2) dipertahankan atau dihapus. | F0-12 |

---

## 2. Spike teknis

Setiap spike menghasilkan ADR (AGENT.md §4.3) dan kode prototipe di branch `spike/S-0x` yang **tidak** di-merge ke `main`.

| ID | Spike | Bergantung | Rujukan | Kriteria selesai | Status | Pelaksana |
| --- | --- | --- | --- | --- | --- | --- |
| S-01 | RLS + `set_config(…, true)` + sqlx + PgBouncer mode transaksi | – | BE §5.3–5.6, V-01 | 50 worker paralel, 2 tenant, 1 juta query: 0 baris tenant lain terbaca; konfigurasi sqlx untuk PgBouncer tercatat; ADR-S01 | DONE | agen-claude-code |
| S-02 | `fred` + Dragonfly: pub/sub, `INCR`, skrip Lua klaim sesi; fan-out WS 3 node | – | BE §8.4, §11, V-02, V-03 | 5.000 koneksi di 3 node: p95 latensi event < 1 detik; skrip Lua atomik saat 3 node login bersamaan (tepat 1 sesi menang); ADR-S02 | DONE | agen-claude-code |
| S-03 | Throughput simpan jawaban di perangkat keras target | Q-005 | BE §13.3, V-04, PRD 10.1 | Prototipe endpoint simpan jawaban + k6: laporan p95/p99 pada 2.000, 5.000, 10.000 VU; ADR-S03 berisi ukuran pool dan jumlah node | BLOCKED (Q-005) | – |
| S-04 | Pilih object storage swakelola (MinIO, Garage, SeaweedFS) dan klien Rust | – | BE §14, V-05 | Uji upload streaming 100 MB, range request, replikasi 2 node, pemulihan 1 node mati; perbandingan lisensi dan pemeliharaan; ADR-S04 | DONE | agen-claude-code |
| S-05 | Cedar: skema, kebijakan BASE + ABAC-01..05, latensi | – | BE §9.6, V-06, PRD 3.5 | p99 evaluasi < 1 ms (PolicySet bawaan, 10 peran); kebijakan lolos validasi skema; ADR-S05 | DONE | agen-claude-code |
| S-06 | Reverse proxy dengan TLS on-demand untuk domain kustom (HyperNGX, Caddy) | – | BE §19.2, V-07, PRD PLT-07 | Subdomain `*.goschool.id`, `*.ezyverse.id` dan 1 domain kustom terbit sertifikat otomatis; WebSocket lewat proxy stabil 1 jam; ADR-S06 | REVIEW | agen-claude-code |
| S-07 | HA dan backup PostgreSQL (failover, PITR) | Q-005 | BE §19.2, PRD 10.4 | Uji failover terdokumentasi, restore PITR ke titik waktu tertentu, ukur RPO/RTO terhadap target PRD; ADR-S07 | BLOCKED (Q-005) | – |

---

## 3. Fase 0 — Fondasi platform

### 3.1 Backend dan infrastruktur

| ID | Tugas | Bergantung | Rujukan | Kriteria selesai khusus | Status | Pelaksana |
| --- | --- | --- | --- | --- | --- | --- |
| F0-01 | Inisialisasi monorepo: workspace Cargo (crate §2.1), `bins/`, `xtask/`, `frontend/` kosong, `docs/` (salin dokumen kontrak, `QUESTIONS.md` dari §1, templat ADR) | – | BE §2 | `cargo build` dan `pnpm install` berhasil; struktur sesuai BE §2.1 | DONE | agen-claude-code |
| F0-02 | Pipeline CI: fmt, clippy `-D warnings`, test, `cargo deny`, `cargo audit`, `sqlx prepare --check`, `xtask check-layers`; frontend lint/typecheck/test/size-check | F0-01 | AGENT.md §5, BE §2.3 | PR yang melanggar salah satu pemeriksaan gagal; SBOM dihasilkan per build | DONE | agen-claude-code |
| F0-03 | Lingkungan dev (Docker Compose): PostgreSQL, PgBouncer, Dragonfly, object storage hasil S-04, Mailpit | F0-01, S-04 | BE §19 | `make dev-up` menjalankan semua layanan; `make dev-seed` menjalankan file seed SQL (seed tenant diisi di F0-05, Q-016) | DONE | agen-claude-code |
| F0-04 | Role database (`ezcbt_owner`, `ezcbt_migrator`, `ezcbt_app`, `ezcbt_platform`, `ezcbt_worker`), binary `ezcbt-migrator`, `ALTER DEFAULT PRIVILEGES` | F0-03 | BE §5.1, §10.1 | Tes: `ezcbt_app` tidak punya `BYPASSRLS` dan bukan pemilik tabel mana pun; migrasi idempoten | DONE | agen-claude-code |
| F0-05 | Skema platform: `organizations` (minimal), `tenants` (npsn unik, `external_refs`, `dek_wrapped`, `authz_epoch`), `tenant_domains`, `plans`, `tenant_settings` (lingkup Q-021) | F0-04 | BE §5.5, §5.7, PRD 4 | Migrasi + repository + tes; `tenant_settings` memuat semua pengaturan PRD 4.6 dengan bawaan; seed dev 2 tenant sintetis untuk `make dev-seed` (Q-016) | DONE | agen-claude-code |
| F0-06 | `TenantResolver` (host → tenant, cache Dragonfly, `tenant_mismatch`) dan `GET /bootstrap` | F0-05, S-01 | BE §5.2 | Tes: host tak dikenal 404 netral; token tenant A di host B → 401 tanpa query data tenant | DONE | agen-claude-code |
| F0-07 | `TenantTx`, templat RLS, kerangka suite isolasi, `xtask isolation-list` | F0-04, S-01 | BE §5.3, §5.4, §5.8 | Query tanpa konteks → 0 baris; suite isolasi berjalan di CI; `isolation-list` kosong | DONE | agen-claude-code |
| F0-08 | `AppError`, amplop galat, katalog kode galat, pesan `id`/`en` | F0-01 | BE §7 | Semua kode di BE §7.2 punya pesan di kedua bahasa; galat 500 tanpa detail internal | DONE | agen-claude-code |
| F0-09 | Konfigurasi (`shared::config`) + modul envelope encryption (KEK/DEK, AES-256-GCM, AAD) | F0-05 | BE §4, §8.6 | Nilai wajib kosong → proses berhenti dengan pesan; tes enkripsi: ciphertext tidak bisa dipindah ke baris/tenant lain; rotasi KEK diuji | DONE | agen-claude-code |
| F0-10 | Identitas: `users`, `IdentityProvider`/`LocalPasswordProvider`, argon2id + verifikasi bcrypt v1.6 + rehash, login/refresh (rotasi, deteksi pakai ulang)/logout, rate limit login | F0-06, F0-07, F0-08, F0-09 | BE §8.1–8.3, §8.5; PRD AUTH-01, 02, 09, 11 | Tes semua kode galat login; 5 gagal → `account_locked` 15 menit; hash sebagai password ditolak | DONE | agen-claude-code |
| F0-11 | `SessionRegistry` (Lua), presence, *Keluarkan sesi lama* (use case, tanpa rute), `force_logout` (lingkup Q-041) | F0-10, S-02 | BE §8.4; PRD AUTH-03, 07, 08; ADR-0007 | 3 node login bersamaan → tepat 1 sesi aktif; sesi lama dicabut dan menerima `force_logout`; Dragonfly tidak tersedia → login siswa ditolak (Q-040) | DONE | agen-claude-code |
| F0-12 | Katalog izin (`catalog.rs`, daftar lengkap izin PRD), skema RBAC (`roles`, `role_hierarchy`, `role_closure`, `role_permissions`, `user_role_assignments`), seed peran sistem per tenant | F0-07, Q-006, F0-22 | BE §9.1–9.3; PRD 3.2, 3.3 | Daftar izin ditinjau dan disetujui pemilik produk; tambah sisi hierarki yang membentuk siklus ditolak; izin efektif sesuai tabel PRD 3.2; penugasan peran tercatat di `audit_logs` dengan pelaku (Q-050) | DONE | agen-claude-code |
| F0-13 | Batasan: SSD, DSD, kardinalitas, prasyarat; `constraint_violation` | F0-12 | BE §9.5; PRD 3.4 | SSD Siswa ↔ staf, kardinalitas Admin Sekolah, prasyarat akun staf aktif, dan pemeriksa DSD punya tes (aturan PRD 3.4 lainnya di tugas pembuat entitasnya, Q-059); dua admin menugaskan bersamaan tidak dapat melanggar kardinalitas; perubahan batasan tercatat di `audit_logs` dengan pelaku (Q-050) | DONE | agen-claude-code |
| F0-14 | `Authorizer` + adapter Cedar: skema, kebijakan BASE, ABAC-01..04 (`enforce`), mode kebijakan, `authz_decision_logs`, `authz_divergences`, cache + `authz_epoch`, job `assignment_expiry` (Q-047) | F0-12, S-05 | BE §9.6–9.8; PRD 3.5, 3.6 | Tes setiap kebijakan; `xtask check-cedar` di CI; gagal tertutup diuji; p99 evaluasi sesuai ADR-S05; perubahan kebijakan dan modenya tercatat di `audit_logs` dengan pelaku (Q-050) | DONE | agen-claude-code |
| F0-15 | Registri rute (`.perm()` / `.public()`), `xtask check-routes`, kerangka suite `tests/authz` | F0-14 | BE §9.9, §18 | Rute tanpa deklarasi membuat CI gagal; setiap rute F0 punya tes izin positif dan negatif | DONE | agen-claude-code |
| F0-16 | Aktivasi peran sesi: `session_active_roles`, `GET`/`PUT /auth/session/roles`, `role_switch_required`, `sessions.authz_epoch`, `GET /auth/me` (Q-071 s.d. Q-076) | F0-13 | BE §9.4; PRD 3.3, 9 | Kombinasi peran yang melanggar DSD tidak pernah aktif bersamaan (memakai pemeriksa DSD F0-13, Q-059); perubahan tercatat di `audit_logs` dengan pelaku (Q-050) | DONE | agen-claude-code |
| F0-17 | Tinjauan simetris dan simulasi: `review/permissions/:key`, `review/users/:id`, `simulate`, `divergences` | F0-14 | BE §9.10; PRD 3.7 | Jawaban "siapa bisa X" dan "Y bisa apa" konsisten satu sama lain untuk seluruh matriks PRD 3.2 (tes properti) | DONE | agen-claude-code |
| F0-18 | API konsol platform: tenant CRUD + status, provisioning manual (seed peran, batasan, pengaturan, admin pertama), impersonasi berizin; tabel `platform_users` dan `impersonation_sessions` (Q-021); `PLATFORM_CONSOLE_HOST` dijadikan wajib di `shared::config` (Q-026) | F0-12, F0-13, Q-002 | PRD PLT-01, PLT-04, 4.4 | Tenant baru siap login < 1 menit setelah dibuat; impersonasi tercatat dengan pelaku di `platform_audit_logs` dan `audit_logs` tenant (Q-050); DSD impersonasi diuji; SSD peran platform ↔ peran tenant dan minimal 2 Super Admin Platform diuji (Q-059) | DONE | agen-claude-code |
| F0-19 | Gateway WebSocket: tiket, `ConnCtx`, `TopicRouter`, subscriber Dragonfly, `seq`, heartbeat/presence, kode 4008, `authz_changed`, `reconnect_hint` | F0-11, F0-14, S-02 | BE §11; PRD 7 | Tes realtime 2 node: urutan `seq`, overflow → 4008, langganan kanal tenant lain ditolak, `authz_changed` memutus langganan yang tak lagi diizinkan | DONE | agen-claude-code |
| F0-20 | Runner job + penjadwal (`jobs`, `job_schedules`, `dedupe_key`), job `partition_maintenance` (Q-045, Q-046, Q-048, Q-049; `assignment_expiry` pindah ke F0-14, Q-047) | F0-07 | BE §12, §10.4 | 3 worker paralel tidak menjalankan job yang sama dua kali; partisi 3 bulan ke depan terbentuk | DONE | agen-claude-code |
| F0-21 | Observability dasar: tracing + OTLP, metrik BE §16, redaksi log | F0-01 | BE §16 | Tes redaksi: field sensitif tidak pernah muncul di keluaran log | DONE | agen-claude-code |
| F0-22 | Audit log tenant (`audit_logs`) dan platform (`platform_audit_logs`, Q-021); pencatatan login (`login_logs`) | F0-10 | PRD AUD-02, AUD-03 | Port `AuditLog` tersedia dan diuji; login staf tercatat di `audit_logs`; setiap login berhasil dan gagal untuk akun yang ada tercatat di `login_logs` (Q-050, Q-054). Aksi sensitif lain dicatat oleh tugas pembuatnya | DONE | agen-claude-code |
| F0-27 | Tindak lanjut Q-042: refresh memperpanjang TTL kunci `session` bila `sid`-nya sama; `claim` memakai perangkat di kunci `presence` bila kunci `session` tidak ada | F0-11 | BE §8.3, §8.4; PRD AUTH-03; Q-042; ADR-0008 | Kunci `session` hilang (kedaluwarsa atau data Dragonfly hilang) dan `presence` berisi perangkat lain → login dari perangkat lain ditolak `account_in_use`; refresh memperpanjang TTL kunci `session` milik sesi itu | DONE | agen-claude-code |
| F0-28 | API Kontrol Akses (Q-058): `/admin/access/permissions`, `/admin/access/roles` (+ `permissions`, `parents`), `/admin/access/assignments`, `/admin/access/constraints`, `/admin/access/policies` | F0-13, F0-14, F0-15, F0-16 | PRD 3.2–3.4, 3.8, 9; BE §9.2–9.5, §9.7 | Setiap rute punya tes izin positif dan negatif; perubahan tercatat di `audit_logs` dengan pelaku; izin terkunci tidak dapat diubah tenant (Q-055) | DONE | agen-claude-code |

### 3.2 Frontend

| ID | Tugas | Bergantung | Rujukan | Kriteria selesai khusus | Status | Pelaksana |
| --- | --- | --- | --- | --- | --- | --- |
| F0-23 | Fondasi frontend: Vite + TS strict, Tailwind v4 + token, shadcn/ui Base UI, shell TailAdmin 2.5.1 (tanpa demo), router tiga area + guard, i18n `id`/`en`, `api-client` hasil generate, Zustand sesi, `ws-client`, `useCan`, PWA dasar | F0-01, F0-06 | FE §2–§10, §12, §14; FV-01, FV-02 | `pnpm build` lulus anggaran bundle FE §4; ESLint aturan FE §20 aktif; tidak ada impor `@base-ui/react` di luar `shared/ui` | DONE | agen-claude-code |
| F0-24 | Halaman login + `ResetLoginModal`, `ApprovalWaitingModal`, penanganan `force_logout`, `ActAsSwitcher` | F0-23, F0-11, F0-16 | FE §8, §9; PRD AUTH-03..08 | E2E alur 1 (FE §19) lulus | DONE | agen-claude-code |
| F0-25 | Konsol platform dasar (daftar/buat/ubah status tenant, impersonasi) dan halaman *Kontrol Akses* (Peran, Penugasan, Batasan, Tinjauan Akses, Simulasi) | F0-23, F0-17, F0-18, F0-28 | FE §9; PRD 3.7, PLT-01, PLT-04 | Admin Sekolah dapat menjawab "siapa bisa X" dan "Y bisa apa" dari UI; tab Kebijakan menampilkan mode (ubah mode menyusul Tahap B/C) | DONE | agen-claude-code |

### 3.3 Penutupan Fase 0

| ID | Tugas | Bergantung | Kriteria selesai | Status | Pelaksana |
| --- | --- | --- | --- | --- | --- |
| F0-26 | Tinjauan Gerbang 0 | Semua F0 | Suite isolasi dan otorisasi hijau di CI; laporan cakupan rute; epic F1 dipecah menjadi tugas rinci | DONE | agen-claude-code |

---

## 4. Fase 1 — Inti ujian (epic)

| ID | Epic | Bergantung | Rujukan PRD | Catatan |
| --- | --- | --- | --- | --- |
| F1-01 | Data master: tahun ajaran, kelas (tingkat sesuai jenjang tenant), mapel, jenis ujian, sesi, ruang | G0 | MST-04, 06, 07, 09 | Sesi dan ruang sebagai entitas |
| F1-02 | Siswa: CRUD, import Excel upsert, foto ZIP, password Kartu Login terenkripsi saat dibuat/diimpor | F1-01 | MST-01..03, 05, 10; AUTH-10 | Batasan SSD dicek saat import |
| F1-03 | Guru dan staf: CRUD, import Excel, penugasan peran awal | F1-01 | MST-08 | |
| F1-04 | Media: upload streaming, magic bytes, URL bertanda tangan | G0 | QB-06; BE §14 | Hasil S-04 |
| F1-05 | Bank soal: paket (kode otomatis), privasi + berbagi, 6 tipe soal, wacana multimedia, validasi kunci/opsi kembar, filter, kunci paket | F1-04 | QB-01..05, 07, 11, 12, 15 | ABAC-02 kepemilikan |
| F1-06 | Import soal: porting parser DOCX (frontend), import Excel, endpoint bulk + deteksi duplikat | F1-05, Q-004 | QB-08, 09, 13 | Validasi ulang di server |
| F1-07 | Export DOCX round-trip | F1-05 | QB-10 | Tes round-trip 5–400 soal |
| F1-08 | Manajemen ujian: CRUD, kartu pengaturan, token + `hide_token`, sesi, potong keterlambatan, peserta per kelas, filter agama | F1-01, F1-05 | EXM-01..08 | SSD pembuat paket soal ↔ Pengawas ujian itu (bawaan mati) dan prasyarat penugasan `exam_room`/`exam_session` diuji (Q-059) |
| F1-09 | Modul `exam_time` + tes paritas v1.6 | F1-08, Q-004, Q-001 | EXM-10; BE §13.2 | `proptest` |
| F1-10 | Mesin status peserta + riwayat status | F1-08 | EXM-11; BE §13.5 | |
| F1-11 | Paper peserta: urutan acak tersimpan, DTO tanpa kunci, URL media | F1-08, F1-04 | STU-04; BE §13.1 | Tes kontrak SEC-001 |
| F1-12 | Simpan jawaban (versi), sync massal, submit, porting penilaian (ADR-0006) | F1-09, F1-10, F1-11, Q-004 | STU-05, RES-01, 02; BE §13.3, §13.4 | Tes *race* submit vs simpan |
| F1-13 | Aplikasi ujian siswa: dashboard, konfirmasi token, halaman pengerjaan, timer berbasis server, antrean offline Dexie, prefetch media, zoom, audio/video, i18n | F1-12, Q-004 | STU-01..15; FE §11 | E2E alur 2; FV-03, FV-04 |
| F1-14 | Anti-cheat dan indikasi fokus (server + klien) | F1-12 | AC-01..06; BE §13.6; FE §11.5 | |
| F1-15 | Halaman admin: data master, bank soal, ujian | F1-01..08 | 6.3–6.5 | |
| F1-16 | Gerbang 1: uji beban k6 10.000 peserta simulasi | F1-12..14, S-03 | PRD 10.1 | Laporan + tindak lanjut |

### 4.1 Tugas rinci Fase 1

Dipecah di F0-26 dari epic di atas. ID `F1-xx.y` merujuk epicnya; epic dianggap selesai bila semua tugas rincinya `DONE`. Setiap tugas juga memenuhi DoD AGENT.md §5: tabel tenant baru masuk suite isolasi, rute baru masuk `tests/authz` (dan `COVERAGE.md`), OpenAPI dan klien TypeScript diperbarui. Nama tabel dan kolom mengikuti PRD 8; rute mengikuti PRD 9; izin mengikuti katalog PRD 3.2. Tugas yang menyentuh hal yang belum tertulis di dokumen mencatatnya di `QUESTIONS.md` lebih dulu.

| ID | Tugas | Bergantung | Rujukan | Kriteria selesai | Status | Pelaksana |
| --- | --- | --- | --- | --- | --- | --- |
| F1-01.1 | Tahun ajaran: `academic_years`, tepat satu aktif per tenant; `/admin/academic-years` | F0-26 | PRD MST-07, 8, 9 | Mengaktifkan satu tahun ajaran menonaktifkan yang lain dalam transaksi yang sama; dua aktivasi bersamaan tetap menyisakan tepat satu yang aktif (tes) | DONE | agen-claude-code |
| F1-01.2 | Kelas: `classes` (`class_code` unik per tenant, otomatis kapital dan tanda hubung; `major`; `grade_level` sesuai jenjang tenant); `/admin/classes` | F0-26 | PRD MST-04, 8, 9 | Kode dinormalisasi sebelum disimpan dan diperiksa keunikannya; pengelompokan tingkat mengikuti jenjang tenant (PRD MST-04) | DONE | agen-claude-code |
| F1-01.3 | Mata pelajaran dan jenis ujian dengan kode (misalnya `PSAT`): `subjects`, `exam_types`; `/admin/subjects`, `/admin/exam-types` | F0-26 | PRD MST-09, 8, 9 | CRUD dengan soft delete; kode tersedia untuk pola kode paket QB-01 | DONE | agen-claude-code |
| F1-01.4 | Sesi dan ruang ujian sebagai entitas: `exam_session_slots`, `rooms` (nama, kapasitas, urutan alami); `/admin/session-slots`, `/admin/rooms` | F0-26 | PRD MST-06, 8, 9 | Daftar diurutkan alami (Sesi 1, 2, … 10) | DONE | agen-claude-code |
| F1-02.1 | Siswa: `students` + akun `users` peran `siswa`; `card_password_enc` (envelope encryption F0-09); SSD Siswa ↔ staf; `/admin/students` CRUD | F1-01.2, F1-01.4 | PRD MST-01, AUTH-10, 3.4, 8, 9; BE §8.6 | Password Kartu Login tidak pernah tersimpan atau tercatat sebagai teks biasa; ciphertext tidak dapat dipindah ke baris atau tenant lain; siswa dapat dinonaktifkan dan dihapus; memberi peran staf ke siswa ditolak `constraint_violation` | DONE | agen-claude-code |
| F1-02.2 | Import Excel siswa dengan upsert berdasarkan username (`calamine`), job `import_students`; `POST /admin/students/import` | F1-02.1, F1-04.1 | PRD MST-02, 3.4 (penegakan); BE §3, §12 | Baris yang menimpa akun berperan lain ditolak dan dilaporkan per baris; batasan SSD dicek ulang; import ulang file yang sama tidak membuat data ganda | DONE | agen-claude-code |
| F1-02.3 | Upload ZIP foto massal, job `import_photos_zip`; `POST /admin/students/photos` | F1-02.1, F1-04.1 | PRD MST-03; BE §12, §14 | Nama file acak; batas ukuran per foto; ZIP dengan rasio dekompresi di atas batas ditolak; pesan galat menyebut penyebab | DONE | agen-claude-code |
| F1-03.1 | Guru dan staf: `staff_profiles` + akun staf, penugasan peran awal lewat port RBAC; CRUD | F0-26, Q-109 | PRD MST-08, SET-05, 3.4, 8; Q-108 | Penugasan awal tunduk batasan (SSD, kardinalitas Admin Sekolah); pemilih pengguna Kontrol Akses dapat memakai daftar staf ini (Q-108) | DONE | agen-claude-code |
| F1-03.2 | Import Excel guru dan staf dengan upsert | F1-03.1 | PRD MST-08, 3.4 (penegakan) | Laporan baris gagal; batasan dicek ulang saat import | DONE | agen-claude-code |
| F1-04.1 | Port `ObjectStorage` + adapter S3 (ADR-0003), `media_assets`, upload streaming `POST /admin/media` | F0-26 | PRD QB-06, 9; BE §14; ADR-0003 | Magic bytes diperiksa dari chunk pertama; SVG, HTML, XML, dan skrip ditolak; berkas di atas 100 MB ditolak tanpa dibaca penuh ke memori; kunci objek `tenants/{tenant_id}/media/…` | DONE | agen-claude-code |
| F1-04.2 | Unduh media lewat URL bertanda tangan `GET /api/v1/media/{media_id}` | F1-04.1 | BE §14 | Tanda tangan salah atau kedaluwarsa ditolak; tanda tangan tenant A tidak membuka media tenant B; range request dilayani; header `Content-Security-Policy: sandbox`, `nosniff`, `Cache-Control` sesuai BE §14 | DONE | agen-claude-code |
| F1-05.1 | Paket soal: `question_packages`, kode otomatis `MAPEL-TINGKAT-JENIS-NNN`, nama guru pembuat, kepemilikan (ABAC-02) dan berbagi lihat/salin; `/admin/question-packages` | F1-01.2, F1-01.3 | PRD QB-01, 02, 15, ABAC-02, 9 | Dua paket yang dibuat bersamaan tidak mendapat nomor sama; Guru hanya melihat paket miliknya atau yang dibagikan; Admin dan Operator melihat semua | DONE | agen-claude-code |
| F1-05.2 | Soal enam tipe: `questions`, `question_options`, `question_pairs`, `question_statements`; validasi kunci dan opsi kembar; `sort_order` stabil; `/admin/question-packages/{id}/questions` | F1-05.1, F1-04.1 | PRD QB-03, 07, 12, 8 | Soal PG, PG Kompleks, dan Benar/Salah tanpa kunci ditolak `missing_answer_key` dengan nomor soal; opsi kembar ditolak `duplicate_options`; urutan soal tetap setelah soal disunting | DONE | agen-claude-code |
| F1-05.3 | Wacana multimedia: `passages`; `/admin/passages` | F1-05.1, F1-04.1 | PRD QB-05, 8, 9 | Gambar berlebar kustom, audio, video (berkas atau URL) dirujuk lewat `media_id`, bukan URL mentah (BE §14) | DONE | agen-claude-code |
| F1-05.4 | Filter jenis soal dan tanpa kunci beserta jumlahnya; paket terkunci setelah ada peserta mulai atau selesai | F1-05.2, F1-10.1 | PRD QB-11, 12 | Perubahan soal pada paket yang terkunci ditolak `package_locked` | DONE | agen-claude-code |
| F1-05.5 | `MarkdownRenderer`: Markdown + KaTeX + gambar berlebar + audio/video kustom (porting v1.x) | F0-26, Q-004 | FE §2, §16; PRD 5.1 | Aturan render tidak berubah dari v1.x | DONE | agen-claude-code |
| F1-06.1 | Import soal massal `POST /admin/question-packages/{id}/questions/bulk` dengan `duplicate_mode`, deteksi duplikat *Sama persis* / *Mirip*, job `import_questions` | F1-05.2 | PRD QB-09; FE §18; BE §12 | 409 `duplicates`; cek dan simpan dalam satu transaksi dengan kunci per paket: dua impor bersamaan file yang sama menghasilkan tepat satu salinan (PRD 6.4); server memvalidasi ulang setiap soal | DONE | agen-claude-code |
| F1-06.2 | Parser DOCX di browser (porting v1.x, JSZip + `DOMParser`) | F1-06.1, Q-004 | PRD QB-08; FE §18 | Aturan pengenalan format tidak berubah dari v1.x; gambar diunggah lewat `POST /admin/media` | DONE | agen-claude-code |
| F1-06.3 | Import Excel soal | F1-06.1 | PRD QB-13 | Validasi server sama dengan F1-06.1 | DONE | agen-claude-code |
| F1-07.1 | Export paket ke DOCX (library `docx`, chunk terpisah) dalam format template import | F1-06.2 | PRD QB-10; FE §18 | Tes Vitest round-trip 5–400 soal (termasuk bergambar dan B/S Majemuk): tipe, kunci, dan jumlah soal sama | DONE | agen-claude-code |
| F1-08.1 | Ujian: `exams`, `exam_questions`; form dua tab, kartu pengaturan, token 6 digit otomatis dan `hide_token`; `/admin/exams` CRUD | F1-05.2, F1-01.3 | PRD EXM-01..03, 8, 9 | Token tidak pernah dikirim ke halaman konfirmasi; ABAC-02 untuk ujian milik guru | DONE | agen-claude-code |
| F1-08.2 | Jadwal dan peserta: `exam_session_windows` (urutan alami), `exam_classes` (berbasis ID kelas), `religion_filter`, `late_cut` | F1-08.1, F1-01.4, F1-02.1 | PRD EXM-05..08, 3.4; Q-059 | SSD pembuat paket soal ↔ Pengawas ujian itu (bawaan mati) dan prasyarat penugasan `exam_room` / `exam_session` diuji (Q-059) | DONE | agen-claude-code |
| F1-09.1 | Modul `domain::exam_time` + tes paritas v1.6 | F1-08.2, Q-004, Q-001 | PRD EXM-07, 10; BE §13.2 | `proptest`: durasi efektif tidak pernah negatif, extension tidak memajukan tenggat, hasil sama untuk WIB/WITA/WIT; batas jendela mengikuti v1.6 sampai Q-001 dijawab | DONE | agen-claude-code |
| F1-10.1 | Status peserta: `exam_participants`, `domain::participant::transition`, `participant_status_history` | F1-08.2 | PRD EXM-11, 8; BE §13.5 | Perpindahan di luar diagram PRD 6.5 ditolak `invalid_transition`; setiap transisi tercatat dengan pelakunya | DONE | agen-claude-code |
| F1-11.1 | Daftar dan mulai ujian siswa: `GET /student/exams`, `POST /student/exams/{id}/start`, `participant_question_orders` (CSPRNG) | F1-10.1 | PRD STU-01, 04, EXM-03, 04, 8, 9; BE §13.1 | Token dikirim ke daftar hanya bila `hide_token` mati; 5 kali salah token memblokir percobaan peserta itu 15 menit; urutan soal dan opsi tersimpan sekali dan sama di perangkat mana pun | DONE | agen-claude-code |
| F1-11.2 | Paper dan state: `GET /student/exams/{id}/paper`, `GET /student/exams/{id}/state` | F1-11.1, F1-04.2 | PRD STU-04, 6.4 (SEC-001), 9; BE §13.1, §14; FE §11.2 | Tes kontrak SEC-001: tanpa `is_correct` dan tanpa kunci pasangan menjodohkan; URL media bertanda tangan berlaku sampai tenggat peserta + 60 menit; respons membawa `server_now` | DONE | agen-claude-code |
| F1-12.1 | Simpan jawaban berversi: `answers` (dipartisi per bulan), `PUT /student/exams/{id}/answers/{qid}`, `POST /student/exams/{id}/answers/sync` (maks. 200) | F1-09.1, F1-11.2 | PRD STU-05, EXM-10, 8, 9; BE §13.3 | Versi lebih lama → 200 `applied: false` (`stale_write`); jawaban di luar batas simpan ditolak; sync diproses dalam satu transaksi | DONE | agen-claude-code |
| F1-12.2 | Submit dan penilaian: `POST /student/exams/{id}/submit`, `domain::scoring` (porting v1.6) dan ADR-0006 | F1-12.1, Q-004 | PRD RES-01, 02, EXM-10; BE §13.3, §13.4 | Tes *race* submit vs simpan: simpan yang datang bersamaan ditolak `invalid_transition`; kegagalan memuat data saat penilaian tidak pernah menyimpan nilai 0 | DONE | agen-claude-code |
| F1-13.1 | Dashboard siswa dan konfirmasi token | F1-11.1 | PRD STU-01, 02; FE §11.1 | Tab Akan Datang/Tersedia (bawaan), Berlangsung, Selesai, Semua; lencana *Diblokir*; anggaran `/exam` < 250 KB gzip tetap terpenuhi | DONE | agen-claude-code |
| F1-13.2 | Halaman pengerjaan: panel nomor soal, ragu-ragu (keyboard), timer dari `server_now`, jam, foto siswa, label tipe soal, halaman hasil | F1-11.2, F1-05.5 | PRD STU-03, 12, 14; FE §11.1, §11.2 | Jam perangkat dimajukan 1 jam: sisa waktu tetap mengikuti server (PRD 6.6); nilai hanya tampil bila server mengirimnya | DONE | agen-claude-code |
| F1-13.3 | Antrean jawaban offline (Dexie), pita *N jawaban belum tersimpan*, submit dari antrean | F1-12.2, F1-13.2 | PRD STU-05, 06, 10.5; FE §11.3, §19 | Koneksi diputus 5 menit dan 10 soal dijawab: setelah pulih, 10 jawaban tersimpan di server dalam 15 detik tanpa tertimpa nilai lama (PRD 6.6); E2E alur 2 (FE §19) | DONE | agen-claude-code |
| F1-13.4 | Prefetch gambar ke Cache API, ukuran tampilan soal (`useQuestionZoom`, porting v1.6), audio/video per soal | F1-13.2, Q-004 | PRD STU-07, 08, 09; FE §11.4, §11.6 | Gambar tetap tampil saat offline; zoom hanya pada kartu soal, juga di Safe Exam Browser | DONE | agen-claude-code |
| F1-14.1 | Anti-cheat server: `exam_violations` (idempoten lewat `client_event_id`, strike sejak `strike_reset_at`, batas tenant), `exam_focus_indicators` (maks. 100 per peserta), batas body dan rate limit | F1-10.1 | PRD AC-02, 03, 04, 06, 8, 9; BE §13.6 | Mencapai batas strike → `diblokir` dalam transaksi yang sama; riwayat pelanggaran tidak pernah dihapus; indikasi fokus bukan strike | DONE | agen-claude-code |
| F1-14.2 | Anti-cheat klien `shared/lib/anticheat`: layar penuh, deteksi pindah tab/jendela, indikasi fokus, sinkron status | F1-14.1, F1-13.2 | PRD AC-01, 04, 05; FE §11.5 | Pelanggaran dan indikasi lewat `outbox` dengan `clientEventId`; status `diblokir` dari server mengeluarkan siswa ke dashboard | DONE | agen-claude-code |
| F1-15.1 | Halaman admin data master (tahun ajaran, kelas, mapel, jenis ujian, sesi, ruang) | F1-01.1, F1-01.2, F1-01.3, F1-01.4 | PRD 6.3, MST-10; FE §16, §17 | Tabel dengan pencarian, jumlah baris 10/25/50/100/Semua, Pilih Banyak | DONE | agen-claude-code |
| F1-15.2 | Halaman admin siswa dan guru/staf, termasuk import | F1-02.3, F1-03.2 | PRD MST-05, 10; FE §16, §17 | Kelas, Sesi, dan Ruang dipilih lewat `SearchableSelect`; nilai lama yang tak ada di master tetap tampil | DONE | agen-claude-code |
| F1-15.3 | Halaman bank soal dan editor (toolbar, tempel gambar, pratinjau, LaTeX, wacana) | F1-05.4, F1-05.5, F1-06.1 | PRD QB-04, 05, 11; FE §16, §18 | Gambar yang ditempel (Ctrl+V) langsung terunggah; badge *Tanpa Kunci* dan banner jumlah | DONE | agen-claude-code |
| F1-15.4 | Halaman ujian: form dua tab dan kartu pengaturan | F1-08.2 | PRD EXM-01, 02; FE §17 | Kartu pengaturan 5/3/2 kolom menurut lebar layar; keterangan sebagai tooltip | DONE | agen-claude-code |
| F1-15.5 | Penugasan bercakupan `class`, `subject`, `exam`, `exam_session`, `exam_room` di API dan UI Kontrol Akses (tindak lanjut Q-108) | F1-01.2, F1-01.3, F1-08.2 | PRD 3.3, 3.4; BE §9.3; Q-108 | Cakupan merujuk entitas master/ujian yang ada di tenant yang sama; prasyarat `exam_room` / `exam_session` ditegakkan | DONE | agen-claude-code |
| F1-15.6 | UI berbagi paket soal dan endpoint daftar guru penerima (tindak lanjut Q-154) | F1-15.3 | PRD QB-15, 3.3; Q-125, Q-154 | Guru tanpa `users:view` dapat memilih penerima; endpoint baru ditetapkan lewat ADR sebelum dibuat; hanya pengguna di tenant yang sama yang tampil | DONE | agen-claude-code |
| F1-16.1 | Gerbang 1: uji beban k6 10.000 peserta simulasi | F1-12.2, F1-13.3, F1-14.2, S-03 | PRD 10.1; BE §18 | Laporan p95/p99 terhadap target PRD 10.1 + tindak lanjut | BLOCKED (Q-005) | – |

---

## 5. Fase 2 — Pengawasan realtime (epic)

| ID | Epic | Bergantung | Rujukan PRD | Catatan |
| --- | --- | --- | --- | --- |
| F2-01 | Implementasi katalog event, penggabungan progres, sweep presence | G1 (dikecualikan, §0) | PRD 7.3, 7.4; BE §11.5, §11.7 | |
| F2-02 | Live Monitoring: kartu status, filter, tampilan kartu/tabel, detail jawaban urutan siswa | F2-01 | PRC-01, 02 | |
| F2-03 | Aksi pengawas tunggal: peringatkan, tambah waktu, buka blokir, buka kembali + waktu, paksa kumpul, keluarkan | F2-02 | PRC-03..08, 12; STU-10, 11 | E2E alur 3 |
| F2-04 | Aksi massal: buka semua blokir, paksa kumpul massal, tambah waktu semua | F2-03 | PRC-05, 07 | E2E alur 4 |
| F2-05 | Panel *Siswa Login di Perangkat Lain* + keputusan massal | F2-02, F2-11 | PRC-09 | |
| F2-06 | Kumpulkan otomatis saat waktu habis + pratinjau jumlah sebelum dinyalakan | F2-03 | PRC-10, 11; BE §12 | |
| F2-07 | Notifikasi staf: `ViolationToastStack`, `DeviceNoticeCard`, `SystemNoticeCard`, lonceng | F2-01 | NTF-01..06 | |
| F2-08 | Laporan Pelanggaran + ekspor Excel | F2-03 | AUD-01 | |
| F2-09 | ABAC Tahap B: penugasan bercakupan ujian/ruang/sesi, `proctor_scope`, ABAC-05..07 `shadow` → `enforce` | F2-02 | PRD 3.3, 3.5, 3.8; PRC-13 | E2E alur 7 |
| F2-11 | Izin pindah perangkat dan reset login: `device_change_requests` (`kind`), `device_approval_pending`, `request_reset` / `auto_retry`, `login_reset_pending` / `login_reset_unavailable`, `device_request_rejected`, aturan `requestStateOf`; rute `POST /admin/students/:id/end-session`, `GET /admin/exams/:id/device-requests`, `POST /admin/exams/:id/device-requests/decide` | F0-11, F0-15, F1-10 | AUTH-04..07; BE §8.1, §8.4 | Dipisah dari F0-11 (Q-041). Kriteria PRD 6.2: izin yang sudah dipakai tidak bisa dipakai lagi dan tidak menghalangi permintaan berikutnya |
| F2-10 | Gerbang 2: checklist paritas 6.7–6.9 | Semua F2 | | |

### 5.1 Tugas rinci Fase 2

Dipecah dari epic di atas; aturan ID, DoD, dan penyelesaian epic sama dengan §4.1. Izin mengikuti katalog kode (`exams:monitor`, `participants:*`, `devices:decide`, `violations:view`); kolom hak `exams:edit` di PRD 9 adalah kunci v1.x. Setiap aksi pengawas mencatat pelakunya (PRC-12) dan mengirim event hanya setelah commit (BE §11.6). Event `maintenance_notice` tidak termasuk; ia mengikuti PLT-09 (P1).

| ID | Tugas | Bergantung | Rujukan | Kriteria selesai | Status | Pelaksana |
| --- | --- | --- | --- | --- | --- | --- |
| F2-01.1 | Langganan kanal ujian: frame `subscribe` ke `exam:{id}:staff` diperiksa `Authorizer` (`exams:monitor`), dan peserta otomatis mengikuti `exam:{id}:students` | G1 (dikecualikan, §0) | BE §11.3, §9.8; Q-084 | Staf tanpa izin, ujian tenant lain, dan siswa yang bukan peserta ditolak; izin yang dicabut menghentikan langganan tanpa login ulang | DONE | agen-claude-code |
| F2-01.2 | Event `participant_progress` dari simpan jawaban dan sync, serta `progress_batch` per koneksi staf | F2-01.1 | PRD 7.3, 7.4; BE §11.5 | Paling banyak 1 event per peserta per 2 detik dan 1 batch per koneksi per detik (tes dengan jam tiruan); simpan jawaban tetap berhasil saat Dragonfly mati | DONE | agen-claude-code |
| F2-01.3 | Job `presence_status_sweep`: status turunan *Sudah Masuk* dari presence, dikirim sebagai `participant_status` hanya saat berubah | F2-01.1 | PRD 7.4; BE §11.7, §12 | Tiap 10 detik per ujian aktif; tiga worker tidak mengirim event ganda; heartbeat tidak memicu event | DONE | agen-claude-code |
| F2-01.4 | Klien staf: langganan per halaman, snapshot saat `seq` melompat atau setelah tersambung lagi, dan polling 10 detik dengan indikator *Realtime terputus* | F2-01.1 | FE §10.2, §10.3, §10.4 | Terputus lebih dari 30 detik beralih ke polling, lalu kembali ke realtime saat pulih (tes dengan soket tiruan) | DONE | agen-claude-code |
| F2-02.1 | `GET /admin/exams/{id}/participants`: status, presence, progres, strike, sisa waktu, dan ringkasan jumlah per status; filter status, kelas, dan pencarian | F2-01.3 | PRD PRC-01, 9; BE §13.2 | Ringkasan selalu sama dengan daftarnya; sisa waktu memakai `exam_time`; 1.000 peserta dimuat tanpa query per peserta | DONE | agen-claude-code |
| F2-02.2 | `GET /admin/exams/{id}/participants/{pid}/answers`: jawaban dalam urutan soal dan opsi milik peserta, dengan status benar/salah per soal | F2-02.1 | PRD PRC-02, 9; BE §13.1, §13.4 | Urutan sama dengan paper peserta itu; status benar/salah berasal dari fungsi penilaian yang sama dengan submit | DONE | agen-claude-code |
| F2-02.3 | Halaman Live Monitoring: enam kartu status, filter, pencarian, tampilan kartu dan tabel, diperbarui realtime | F2-01.2, F2-01.4, F2-02.1 | PRD PRC-01; FE §10.4, §16 | Angka kartu berubah tanpa muat ulang saat siswa mulai, menjawab, diblokir, dan selesai (E2E) | DONE | agen-claude-code |
| F2-02.4 | Dialog detail jawaban peserta | F2-02.2, F2-02.3 | PRD PRC-02; FE §18 | Soal bergambar, rumus, dan enam tipe soal tampil; kunci hanya tampil bagi staf | DONE | agen-claude-code |
| F2-03.1 | Peringatkan: `exam_warnings`, `POST .../{pid}/warn`, event `proctor_warning`, dan `POST /student/exams/{id}/warnings/{wid}/ack` | F2-01.1 | PRD PRC-03, 12, STU-11; 7.3, 9 | Pelaku dan waktu *Saya Mengerti* tercatat; siswa hanya dapat mengonfirmasi teguran miliknya; `ack` ulang tidak mengubah waktunya | DONE | agen-claude-code |
| F2-03.2 | Tambah waktu satu atau semua peserta: `exam_time_extensions`, `POST /admin/exams/{id}/extend-time`, event `time_extension` | F2-01.1 | PRD PRC-04, 12, STU-10; BE §13.2 | 5/10/15/30 menit, maks. 120, alasan maks. 200 karakter; tenggat di `state`, simpan jawaban, dan submit ikut berubah; pengiriman ulang dengan kunci idempoten yang sama tidak menambah dua kali | DONE | agen-claude-code |
| F2-03.3 | Buka blokir dan Buka Kembali mode *Lanjutkan*: `unblock`, `reopen`, event `unblocked` dan `reopened` | F2-03.2 | PRD PRC-05, 06, 12, AC-03; BE §13.5, §13.6 | `no_time_left` bila waktu habis dan tambahan kurang; strike dihitung ulang sejak buka blokir; riwayat pelanggaran tidak terhapus dan mencatat `unblocked_at/by`, `resolved_at/by` | DONE | agen-claude-code |
| F2-03.4 | Paksa Kumpul dan Keluarkan: `exam_force_submits`, `force-submit`, `kick`, event `force_submitted` dan `kick` | F2-01.1 | PRD PRC-07, 08, 12; Q-130, Q-146 | Hanya peserta yang sudah mulai dapat dikumpulkan paksa, dan nilainya sama dengan submit biasa; Keluarkan memutus semua sesi peserta dan mengembalikannya ke `terjadwal`; paksa kumpul bersamaan dengan submit siswa menghasilkan tepat satu pengumpulan | DONE | agen-claude-code |
| F2-03.5 | Aksi pengawas di Live Monitoring: dialog peringatkan, tambah waktu, buka blokir, buka kembali, paksa kumpul, dan keluarkan | F2-02.3, F2-03.1, F2-03.2, F2-03.3, F2-03.4 | PRD PRC-03..08; FE §15, §16 | Aksi yang tampil mengikuti izin dan status peserta; `no_time_left` ditampilkan dengan tambahan waktu yang dibutuhkan | DONE | agen-claude-code |
| F2-03.6 | Sisi siswa: `ProctorWarningModal` dengan bunyi dan `ack`, timer mengikuti `time_extension`, serta alur `force_submitted`, `kick`, `unblocked`, dan `reopened` | F2-03.1, F2-03.2, F2-03.3, F2-03.4 | PRD STU-10, 11, AC-05; FE §10.4, §15 | E2E alur 3 lulus; teguran tidak dapat ditutup dengan `Esc`; jawaban yang tertunda dikirim sebelum siswa dikeluarkan | DONE | agen-claude-code |
| F2-04.1 | `unblock-all` dan `force-submit-all` dengan `Idempotency-Key` | F2-03.3, F2-03.4 | PRD PRC-05, 07, 9 | Respons `{processed, skipped: [{id, reason}]}`; satu peserta yang gagal tidak membatalkan yang lain; pengiriman ulang memberi hasil yang sama | DONE | agen-claude-code |
| F2-04.2 | Dialog massal: *Buka Semua Blokir*, paksa kumpul dari kartu *Sedang Ujian* dengan persentase terjawab dan konfirmasi kedua, dan tambah waktu semua | F2-03.5, F2-04.1 | PRD PRC-04, 05, 07; FE §16 | E2E alur 4 lulus; peserta yang gagal disebut namanya beserta alasannya | DONE | agen-claude-code |
| F2-11.1 | Permintaan pindah perangkat dan reset login di sisi login: `device_change_requests`, `request_reset`, `auto_retry`, aturan `request_state_of`, empat kode galatnya, dan event `device_event` | F0-11, F0-15, F1-10 | PRD AUTH-04..06, 7.3; BE §8.1, §8.4; Q-041 | Kredensial tetap diperiksa lebih dulu; izin yang sudah dipakai tidak bisa dipakai lagi dan tidak menghalangi permintaan berikutnya; tanpa ujian hari itu → `login_reset_unavailable`; tiga node yang login bersamaan menyisakan tepat satu sesi | DONE | agen-claude-code |
| F2-11.2 | Keputusan pengawas: `GET .../device-requests`, `POST .../device-requests/decide` (satu atau banyak), dan `POST /admin/students/{id}/end-session` | F2-11.1 | PRD AUTH-04, 06, 07, PRC-09, 12; 9 | Izin berlaku 15 menit; permintaan lebih dari 15 menit dilewati setujui massal; penolakan membawa `details.reason`; *Keluarkan sesi lama* hanya untuk akun siswa dan tidak mengubah status ujian | DONE | agen-claude-code |
| F2-05.1 | Panel *Siswa Login di Perangkat Lain* dengan badge jenis, Setujui/Tolak Terpilih, dan modal login siswa memakai server asli | F2-02.3, F2-11.2 | PRD PRC-09, AUTH-05, 06; FE §8, §10.4 | E2E alur 1 lulus dari permintaan sampai siswa masuk; permintaan lebih dari 15 menit ditandai dan dilewati *Pilih Semua* | DONE | agen-claude-code |
| F2-06.1 | Job `auto_submit_expired`: `exam_force_submits` dengan pelaku sistem dan satu `system_notice` per ujian | F2-03.4 | PRD PRC-10, NTF-04; BE §12, §13.2 | Dengan tiga worker, setiap peserta dikumpulkan tepat sekali; peserta yang lewat ≤ 2 menit tidak tersentuh; tenant yang setelannya mati tidak diproses | DONE | agen-claude-code |
| F2-06.2 | Sakelar *Kumpulkan otomatis saat waktu habis* dengan pratinjau jumlah peserta ujian lama dan konfirmasi | F2-06.1 | PRD PRC-11, SET-02 | Jumlah pratinjau sama dengan yang dikumpulkan job pada putaran pertama | DONE | agen-claude-code |
| F2-07.1 | Lonceng di server: `notifications` per pengguna dari pelanggaran, perangkat, dan tindakan sistem | F2-01.1, F2-06.1, F2-11.2 | PRD NTF-04, 05, 06, 8 | Hanya staf tenant yang sama yang menerima; notifikasi tetap tersimpan bagi staf yang sedang offline | DONE | agen-claude-code |
| F2-07.2 | `ViolationToastStack`, `DeviceNoticeCard`, `SystemNoticeCard`, dan bunyi | F2-01.4, F2-03.5, F2-05.1, F2-06.1 | PRD NTF-01..04; FE §15, §16 | 200 pelanggaran dari 200 siswa dalam 10 detik: paling banyak 4 kartu, bunyi sekali, dan halaman tetap dapat dipakai | DONE | agen-claude-code |
| F2-07.3 | Lonceng di header dengan tautan ke Live Monitoring ujian terkait | F2-02.3, F2-07.1 | PRD NTF-02, 05 | Kartu yang ditutup atau tidak sempat tampil tetap ada di lonceng, juga setelah muat ulang | DONE | agen-claude-code |
| F2-08.1 | `GET /admin/exams/{id}/violations` dan `/focus-indicators`: satu linimasa pelanggaran, indikasi fokus, teguran, paksa kumpul, tambah waktu, dan perpindahan perangkat | F2-03.1, F2-03.4, F2-06.1, F2-11.2 | PRD AUD-01, 9 | Filter jenis, kelas, dan peserta; pelaku staf dan sistem dibedakan; paginasi cursor tetap urut lintas jenis | DONE | agen-claude-code |
| F2-08.2 | Halaman Laporan Pelanggaran dan ekspor Excel | F2-08.1 | PRD AUD-01; FE §16 | Isi Excel sama dengan daftar setelah difilter | DONE | agen-claude-code |
| F2-09.1 | `proctor_scope` dan ABAC-05 mode `shadow`: aksi pengawasan hanya pada ujian, ruang, atau sesi yang ditugaskan | F2-02.1 | PRD 3.3, 3.5, 3.8; BE §9.6, §9.7 | Setiap rute pengawasan punya kasus di dalam dan di luar cakupan; bawaan (semua ujian) tidak berubah; divergensi tercatat tanpa menolak | DONE | agen-claude-code |
| F2-09.2 | ABAC-06 (30 menit sebelum sampai 60 menit setelah jendela sesi) dan ABAC-07 (konflik kepentingan, opsional) mode `shadow` | F2-09.1 | PRD 3.5; BE §9.6, §9.7; Q-059 | Batas waktu diuji tepat di tepinya dan mengikuti `tenant_settings`; ABAC-07 bawaan mati | DONE | agen-claude-code |
| F2-09.3 | Daftar peserta, detail jawaban, permintaan perangkat, Laporan Pelanggaran, langganan, dan notifikasi mengikuti cakupan penugasan; penugasan ruang atau sesi dapat membukanya (ADR-0034) | F2-07.1, F2-09.2 | PRD PRC-13, NTF-06; BE §11.3 | Pengawas Ruang 3 tidak melihat peserta atau menerima event ruang lain; penugasan yang berakhir menghentikan langganan | DONE | agen-claude-code |
| F2-09.4 | Pengaturan `proctor_scope` dan mode ABAC-05..07 (`shadow` → `enforce`) di *Kontrol Akses*, beserta divergensinya | F2-03.5, F2-09.3 | PRD 3.7, 3.8, SET-04; FE §9 | E2E alur 7 lulus; `enforce` dapat dikembalikan ke `shadow` tanpa deploy | DONE | agen-claude-code |
| F2-10.1 | Tinjauan Gerbang 2 | Semua F2 | PRD 6.7, 6.8, 6.9 | Checklist paritas PRD 6.7–6.9 lulus dengan bukti per baris; kriteria penerimaan 6.2 dan 6.9 lulus; epic F3 dipecah menjadi tugas rinci | DONE | agen-claude-code |

Hal yang belum tertulis di dokumen dan dicatat di `QUESTIONS.md` saat tugasnya dimulai:

| Tugas | Yang belum ditetapkan |
| --- | --- |
| F2-01.3 | Penjadwalan tiap 10 detik; `job_schedules` memakai cron per menit |
| F2-03.1 | Tempat dan pengelola preset pesan teguran (SET-06 ada di F3-08) |
| F2-03.2 | Bentuk body `extend-time` untuk satu dan semua peserta |
| F2-06.2, F2-09.4 | Rute menyimpan setelan; `GET/PUT /admin/settings` ada di F3-08 |
| F2-07.1 | Rute membaca dan menandai notifikasi (tidak ada di PRD 9), dan masa simpannya |
| F2-08.2 | Excel disusun di browser atau lewat job, dan izinnya |
| F2-09.1 | Nama nilai `proctor_scope`: PRD menulis `all_exams`, database memakai `all` |

---

## 6. Fase 3 — Hasil dan administrasi (epic)

| ID | Epic | Bergantung | Rujukan PRD | Catatan |
| --- | --- | --- | --- | --- |
| F3-01 | Hasil ujian: daftar nilai, filter, ekspor Excel berkop, ekspor belum mengerjakan | G2 | RES-06, 07, 09 | |
| F3-02 | Koreksi esai manual | F3-01 | RES-03 | |
| F3-03 | Koreksi esai AI: job, sumber kunci (platform/sekolah), kuota | F3-02 | RES-04; BE §15 | |
| F3-04 | Hitung ulang nilai | F3-01 | RES-05 | |
| F3-05 | Analisis nilai dan butir soal | F3-01 | RES-08 | |
| F3-06 | Administrasi cetak: Kartu Login (dekripsi password), Daftar Hadir, Berita Acara (isi lalu cetak) | G2 | ADM-01..07; FE §13 | E2E alur 6 |
| F3-07 | Remedial/Susulan | F3-01 | EXM-09 | |
| F3-08 | Pengaturan tenant | G2 | SET-01..06 | |
| F3-09 | UI audit dan riwayat login | G2 | AUD-02, 03 | |
| F3-10 | Gerbang 3: paritas v1.6 100% di staging | Semua F3 | PRD bagian 6 | |
| F3-11 | Pemulihan akun: buka kunci akun dan password Kartu Login baru | G2 | AUTH-02, 10 | Ditemukan belum bertugas di F2-10.1 |

### 6.1 Tugas rinci Fase 3

Dipecah di F2-10.1 dari epic di atas; aturan ID, DoD, dan penyelesaian epic sama dengan §4.1. Izin mengikuti katalog kode (`results:*`, `administration:*`, `credentials:*`, `settings:*`, `audit:view`, `accounts:unlock`); kunci `analytics:*` dan `exams:edit` di PRD 9 adalah kunci v1.x. Teks tebal menandai informasi yang belum ada di dokumen: tugas itu mencatatnya di `QUESTIONS.md` sebelum menulis kode. Yang sudah selesai di fase sebelumnya tidak diulang: RES-01 dan RES-02 (F1-12), SET-04 (F2-09.4), SET-05 (F1-03, F1-15), AUD-01 (F2-08), dan sakelar kumpul otomatis SET-02 (F2-06.2).

| ID | Tugas | Bergantung | Rujukan | Kriteria selesai | Status | Pelaksana |
| --- | --- | --- | --- | --- | --- | --- |
| F3-01.1 | `GET /admin/exams/{id}/results`: daftar nilai dengan pencarian, filter kelas dan status (termasuk *Belum Mengerjakan*), dan kartu rekap | F2-10.1 | PRD RES-06, 9; BE §13.4 | Kartu rekap selalu sama dengan daftarnya; siswa yang belum mulai ikut tampil; 1.000 peserta dimuat tanpa query per peserta; izin `results:view` menurut cakupannya | READY | – |
| F3-01.2 | Ekspor Excel berkop daftar nilai dan daftar siswa yang belum mengerjakan | F3-01.1, F3-08.1 | PRD RES-07, 09; BE §12 (`export_results`) | Kop, KODE SOAL, MAPEL, KELAS, dan nama berkas mengikuti RES-07; isi berkas sama dengan daftar di layar; ekspor tercatat di audit. **Rute belum ada di PRD 9** | WAITING | – |
| F3-01.3 | Halaman *Hasil*: tabel nilai, kartu rekap, filter, dan tombol ekspor dengan pemilih kelas berkelompok | F3-01.1, F3-01.2 | PRD RES-06, 07, 09; FE §16 | Keadaan kosong, memuat, dan galat tersedia; tanpa `exports:create` tombol ekspor tidak ada; lolos uji aksesibilitas | WAITING | – |
| F3-02.1 | Tabel `essay_grades` dan `PUT /admin/exams/{id}/essay-grades/{aid}`: skor, catatan guru, dan nilai akhir yang dihitung ulang dalam transaksi yang sama | F3-01.1 | PRD RES-03, 8, 9; BE §13.4; ADR-0006 | Skor di luar bobot soal ditolak; dua guru yang menyimpan bersamaan tidak menghasilkan nilai akhir yang salah; penilai tercatat. Cara skor guru dihitung ditetapkan di tugas ini (ADR-0006) | WAITING | – |
| F3-02.2 | Halaman *Koreksi Esai* dengan filter per kelas dan per pertanyaan | F3-02.1, F3-01.3 | PRD RES-03; FE §16 | Jawaban, bobot, dan skor tampil berdampingan; isian yang belum disimpan tidak hilang tanpa peringatan; lolos uji aksesibilitas | WAITING | – |
| F3-03.1 | Pengaturan AI: sumber kunci (platform atau sekolah), penyedia, model, kunci API tulis-saja, sakelar, kuota harian, batas peran, dan system prompt | F3-08.2 | PRD SET-03, 4.5; BE §8.6, §15 | Kunci API terenkripsi dengan DEK tenant dan tidak pernah dikembalikan API atau tercatat di log; perubahan tercatat di audit tanpa nilai kunci | WAITING | – |
| F3-03.2 | Port `AiGrader` dengan adapter Gemini, OpenAI, dan Anthropic | F3-03.1 | PRD RES-04; BE §15 | Nama, NISN, dan identitas siswa tidak ada di permintaan ke penyedia (tes atas isi permintaan); setiap adapter diuji dengan server tiruan, termasuk galat dan batas waktu | WAITING | – |
| F3-03.3 | `POST /admin/exams/{id}/ai-grade`: job `ai_grade_answers`, tabel `ai_grading_jobs` dan `ai_grading_suggestions`, serta kuota per jawaban | F3-02.1, F3-03.2 | PRD RES-04, 4.5, 8, 9; BE §12, §15 | Hasilnya hanya saran dan tidak mengubah nilai; kuota tidak terlampaui walau beberapa job berjalan bersamaan; kunci sekolah yang gagal menggagalkan job dengan pesan jelas tanpa memakai kuota platform | WAITING | – |
| F3-03.4 | Tampilan saran AI di *Koreksi Esai* dan halaman pengaturan AI | F3-02.2, F3-03.3, F3-08.3 | PRD RES-04, SET-03; FE §16 | Skor baru tersimpan setelah guru menyimpannya; kemajuan job, kuota habis, dan kegagalan dijelaskan; kunci yang tersimpan tidak ditampilkan | WAITING | – |
| F3-04.1 | `POST /admin/exams/{id}/recalculate-scores`: job `recalculate_scores` dan tabel `score_recalculations` | F3-02.1 | PRD RES-05, 6.13, 8, 9; BE §12, §13.4 | Kunci soal diperbaiki setelah 300 peserta selesai: 300 nilai diperbarui, jawaban dan nilai esai tidak berubah, dan aksinya tercatat di audit | WAITING | – |
| F3-04.2 | Tombol *Hitung Ulang Nilai* di halaman *Hasil* dengan konfirmasi dan kemajuan job | F3-01.3, F3-04.1 | PRD RES-05; FE §16 | Jumlah peserta yang terkena disebut sebelum dijalankan; daftar nilai dimuat ulang setelah selesai; tanpa `results:recalculate` tombolnya tidak ada | WAITING | – |
| F3-05.1 | Perhitungan *Analisis Nilai* dan *Analisis Butir Soal*: tingkat kesukaran, daya beda, dan efektivitas pengecoh | F3-01.1 | PRD RES-08; BE §13.4 | Hasil sama dengan contoh yang dihitung tangan dan dengan v1.6 pada data sintetis yang sama; peserta terlalu sedikit tidak menghasilkan angka menyesatkan. **Rute belum ada di PRD 9** | WAITING | – |
| F3-05.2 | Halaman *Analisis Nilai* dan *Analisis Butir Soal* | F3-05.1, F3-01.3 | PRD RES-08; FE §16 | Setiap angka disertai artinya; grafik dapat dibaca tanpa warna; lolos uji aksesibilitas | WAITING | – |
| F3-06.1 | `GET /admin/school-profile` terbatas dan data cetak per kelas atau per ruang | F3-08.1 | PRD ADM-03, 05, 06, 07, 9; FE §13 | Guru dan Pengawas membaca kop, logo, dan tanda tangan tanpa akses ke pengaturan lain; urutan dari server: per kelas menurut nama, per ruang menurut kelas lalu nama. Rute data cetak **belum ada di PRD 9** | WAITING | – |
| F3-06.2 | `GET/PUT /admin/exams/{id}/reports`: isi Berita Acara (waktu, penanggung jawab, proktor, pengawas, peserta tidak mengerjakan, catatan) | F3-06.1 | PRD ADM-04, 9 | Berita Acara yang belum diisi dikenali server; izin `administration:view` dan `administration:update` menurut cakupannya; perubahan bersamaan tidak saling menimpa diam-diam | WAITING | – |
| F3-06.3 | Use case `RevealCardPasswords`: membuka password Kartu Login untuk dicetak | F2-10.1 | PRD ADM-01, AUTH-10, 3.5; BE §8.6 | Hanya `credentials:decrypt`; ditolak saat impersonasi (ABAC-04); setiap pembukaan menulis audit tanpa password; password tidak masuk log atau cache. **Rute belum ada di PRD 9** | DONE | agen-claude-code |
| F3-06.4 | Shell `layouts/print`, menu *Administrasi* dengan pemilih banyak kelas, dan cetak Daftar Hadir | F3-06.1 | PRD ADM-01, 02, 03, 05, 06, 07; FE §13 | Pratinjau A4 menunjukkan batas halaman; dialog cetak hanya terbuka lewat tombol *Cetak*; akun Guru mencetak Daftar Hadir satu ruang dengan kop, logo, dan tanda tangan | WAITING | – |
| F3-06.5 | Form dan cetak Berita Acara | F3-06.2, F3-06.4 | PRD ADM-02, 04, 06, 07; FE §13, §19 | E2E alur 6 lulus; Berita Acara yang belum diisi tidak dapat dicetak | WAITING | – |
| F3-06.6 | Cetak Kartu Login | F3-06.3, F3-06.4 | PRD ADM-01, 02, 03, 05, 06; FE §13 | Hanya Admin dan Operator; password hanya ada di memori halaman cetak dan dibuang saat ditutup; jarak antar kartu 3 mm | WAITING | – |
| F3-07.1 | `POST /admin/exams/{id}/derive`: Remedial (nilai < KKM) dan Susulan (belum mengerjakan) | F3-01.1 | PRD EXM-09, 8, 9 | Mewarisi paket, KKM, durasi, agama, dan Tampil Token dengan token baru; hanya siswa terpilih menjadi peserta; kiriman ulang tidak membuat ujian kedua | WAITING | – |
| F3-07.2 | Dialog *Buat Remedial/Susulan*: target otomatis, pencarian, Pilih Banyak, dan judul yang dapat diedit | F3-01.3, F3-07.1 | PRD EXM-09; FE §16 | Target awal sama dengan hitungan server; judul paling panjang 200 karakter; tanpa siswa yang memenuhi ada penjelasannya | WAITING | – |
| F3-08.1 | Profil sekolah dan kepala sekolah di server, termasuk logo dan tanda tangan atau stempel | F2-10.1 | PRD SET-01, 9; BE §14 | Logo dan tanda tangan tersimpan di prefix tenant dan tidak dapat dibaca tenant lain; berkas bukan gambar ditolak; perubahan tercatat di audit | IN_PROGRESS | agen-claude-code |
| F3-08.2 | `GET/PUT /admin/settings`: batas strike, toleransi waktu, kebijakan password, preset teguran, dan nilai bawaan PRD 4.6 | F2-10.1 | PRD SET-02, 06, 4.6, 9; ADR-0028 | Field keamanan butuh `settings:security`; nilai baru berlaku tanpa login ulang; nilai lama dan baru tercatat di audit. Isi kebijakan password **belum dirinci di PRD** | READY | – |
| F3-08.3 | Halaman *Pengaturan*: Profil Sekolah, Keamanan, dan Preset Teguran | F3-08.1, F3-08.2 | PRD SET-01, 02, 06; FE §16 | Kumpul otomatis (F2-06.2) tetap bekerja di halaman yang sama; galat server dipetakan ke isiannya; lolos uji aksesibilitas | WAITING | – |
| F3-09.1 | Baca audit log tenant dan riwayat login per pengguna | F2-10.1 | PRD AUD-02, 03, 3.7; BE §8 | Halaman berurutan stabil saat data bertambah; filter memakai kode aksi yang sudah dicatat; izin `audit:view`; impersonasi platform terlihat Admin Sekolah. **Rute belum ada di PRD 9** | READY | – |
| F3-09.2 | Halaman *Audit* dan *Riwayat Login* | F3-09.1 | PRD AUD-02, 03; FE §16 | Setiap kode aksi punya nama yang mudah dipahami; waktu memakai zona sekolah; lolos uji aksesibilitas | WAITING | – |
| F3-11.1 | `POST /admin/users/unlock`: buka kunci per akun, massal, dan untuk akun staf | F2-10.1 | PRD AUTH-02, 9; BE §8.5 | Akun yang dibuka langsung dapat login, juga bila hitungannya berasal dari cadangan PostgreSQL; aksi massal melaporkan yang dilewati; izin `accounts:unlock`; tercatat di audit | DONE | agen-claude-code |
| F3-11.2 | `POST /admin/students/credentials/reset`: password Kartu Login baru per siswa dan massal | F2-10.1 | PRD AUTH-10, 9; BE §8.6 | Password lama langsung ditolak; password baru tersimpan terenkripsi dan tidak masuk log; izin `credentials:reset` menurut cakupannya. Nasib sesi yang sedang aktif **belum tertulis** | DONE | agen-claude-code |
| F3-11.3 | Tombol *Buka Kunci* dan *Buat Password Baru* di halaman Siswa dan Pengguna Sistem | F3-11.1, F3-11.2 | PRD AUTH-02, 10; FE §16 | Akun yang terkunci terlihat di daftar; pembuatan password massal meminta konfirmasi dengan jumlah siswa; tombol mengikuti izin | DONE | agen-claude-code |
| F3-10.1 | Tinjauan Gerbang 3 | Semua F3 | PRD bagian 6, 3 | Checklist paritas v1.6 seluruh PRD bagian 6 lulus 100% di staging dengan bukti per baris; kriteria penerimaan 6.13 lulus; epic F4 dipecah menjadi tugas rinci | WAITING | – |

---

## 7. Fase 4 — Migrasi dan pilot (epic)

| ID | Epic | Bergantung | Rujukan PRD | Catatan |
| --- | --- | --- | --- | --- |
| F4-01 | ETL v1.6 → tenant + laporan rekonsiliasi (jumlah entitas, nilai dihitung ulang identik) | G3 | PRD 12, 3.9 | Termasuk enkripsi `plain_password` dan penulisan ulang tautan media |
| F4-02 | Pendaftaran mandiri di goschool.id (NPSN unik + verifikasi email → trial) | G3, Q-003 | PLT-02; PRD 4.4 | |
| F4-03 | Kuota dan metrik penggunaan per tenant | G3 | PLT-03, PLT-06 | |
| F4-04 | Perhitungan siswa aktif (puncak per tahun ajaran) dan data tagihan untuk faktur manual | F4-03 | PRD 4.5, PLT-10 | |
| F4-05 | Ekspor data tenant lengkap dan penghapusan permanen | G3 | PLT-05; PRD 10.3 | |
| F4-06 | Infrastruktur produksi: host, reverse proxy, HA PostgreSQL, backup lokasi kedua, runbook | S-06, S-07, Q-005 | PRD 10.4; BE §19 | |
| F4-07 | Pentest eksternal + perbaikan | F4-06 | PRD 10.2 | |
| F4-08 | Pilot 1–2 sekolah dengan ujian nyata berskala kecil | F4-01, F4-06 | PRD 13 | ABAC Tahap B diamati dalam mode shadow selama pilot |
| F4-09 | Checklist GA | Semua F4 | PRD 13 | |

---

## 8. Backlog setelah GA (P1/P2)

| Kandidat | Rujukan PRD | Prio |
| --- | --- | --- |
| Domain kustom per sekolah | PLT-07 | P1 |
| Kalender kapasitas | PLT-08 | P1 |
| Pengumuman pemeliharaan | PLT-09 | P1 |
| Faktur otomatis, payment gateway; tabel `subscriptions` (Q-021) | PLT-10 | P1/P2 |
| MFA TOTP | AUTH-12 | P1 |
| ABAC Tahap C: template kebijakan per tenant, ABAC-08/09, peran kustom (termasuk `POST`/`PATCH /admin/access/roles` dan `PUT /admin/access/roles/:id/parents`, Q-093), Auditor (dengan DSD Auditor ↔ Operator/Admin Sekolah, Q-059) | PRD 3.8 | P1 |
| ABAC Tahap D: persetujuan empat mata, kampanye tinjauan | PRD 3.8 | P2 |
| Salin ujian ke tahun ajaran baru | EXM-12 | P1 |
| File konfigurasi SEB | STU-16 | P1 |
| Profil Saya offline | STU-15 | P1 |
| Leger nilai | RES-10 | P1 |
| Kertas F4, PDF di server | ADM-08, ADM-09 | P1/P2 |
| Draft soal offline, perbaikan keterbatasan import ulang | QB-14, QB-16 | P1 |
| Tampilan per tenant | SET-07 | P1 |
| Retensi log per paket | AUD-04 | P1 |
| API impor data master dari sistem lain | MST-11 | P2 |
| SSO dengan SIM Sekolah (OIDC) | PRD 4.3, BE §5.7 | P2 |

---

## 9. Riwayat dokumen

| Versi | Tanggal | Perubahan |
| --- | --- | --- |
| 1.0 | 30 Nov 2026 | Versi awal: spike, Fase 0 rinci, Fase 1–4 epic |
| 1.1 | 5 Des 2026 | F0-11 dipersempit; bagian yang menunggu ujian dan registri rute dipindah ke F2-11 (Q-041) |
| 1.2 | 5 Des 2026 | F0-27 ditambahkan untuk jawaban Q-042 |
| 1.3 | 5 Des 2026 | Job `assignment_expiry` dipindah dari F0-20 ke F0-14 (Q-047) |
| 1.4 | 8 Des 2026 | Penerimaan F0-22 dipersempit; pencatatan audit penugasan, batasan, kebijakan, peran aktif, dan impersonasi menjadi kriteria F0-12, F0-13, F0-14, F0-16, dan F0-18 (Q-050) |
| 1.5 | 8 Des 2026 | F0-28 (API Kontrol Akses) ditambahkan; F0-25 bergantung padanya (Q-058) |
| 1.6 | 8 Des 2026 | Aturan PRD 3.4 yang bergantung pada entitas lain menjadi kriteria F0-16, F0-18, F1-08, dan tugas Auditor (P1) (Q-059) |
| 1.7 | 8 Des 2026 | `GET /auth/me`, `GET /auth/session/roles`, dan `sessions.authz_epoch` masuk F0-16 (Q-071, Q-073, Q-076) |
| 1.8 | 29 Des 2026 | Epic Fase 2 dipecah menjadi tugas rinci (§5.1) |
| 1.9 | 2 Jan 2027 | Epic Fase 3 dipecah menjadi tugas rinci (§6.1); epic F3-11 ditambahkan untuk AUTH-02 dan AUTH-10 (F2-10.1) |
