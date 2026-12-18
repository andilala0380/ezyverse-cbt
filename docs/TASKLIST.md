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
| S-06 | Reverse proxy dengan TLS on-demand untuk domain kustom (HyperNGX, Caddy) | – | BE §19.2, V-07, PRD PLT-07 | Subdomain `*.goschool.id`, `*.ezyverse.id` dan 1 domain kustom terbit sertifikat otomatis; WebSocket lewat proxy stabil 1 jam; ADR-S06 | READY | – |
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
| F0-26 | Tinjauan Gerbang 0 | Semua F0 | Suite isolasi dan otorisasi hijau di CI; laporan cakupan rute; epic F1 dipecah menjadi tugas rinci | IN_PROGRESS | agen-claude-code |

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

---

## 5. Fase 2 — Pengawasan realtime (epic)

| ID | Epic | Bergantung | Rujukan PRD | Catatan |
| --- | --- | --- | --- | --- |
| F2-01 | Implementasi katalog event, penggabungan progres, sweep presence | G1 | PRD 7.3, 7.4; BE §11.5, §11.7 | |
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
