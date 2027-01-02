# QUESTIONS.md — Pertanyaan terbuka Ezyverse CBT v2.0

Format dan alur status: AGENT.md §4.2 (`OPEN` → `ANSWERED` → `APPLIED`).
Q-001 s.d. Q-006 disalin dari TASKLIST.md §1 saat F0-01. Field yang tidak tercatat di sumber ditulis apa adanya, tidak dikarang.

## Q-001 · ANSWERED · 2026-12-26
- Tugas: F1-09 (finalisasi)
- Dokumen: TASKLIST.md §1; ARCHITECTURE-BACKEND.md §13.2
- Pertanyaan: Apakah tambahan waktu (Tambah Waktu, Buka Kembali dengan waktu) juga memperpanjang batas jendela sesi, atau hanya durasi peserta?
- Dampak bila salah: (tidak tercatat di TASKLIST §1). Sampai dijawab, perilaku v1.6 dipertahankan lewat porting.
- Opsi yang terlihat: (a) hanya durasi peserta, (b) durasi peserta dan batas jendela sesi.
- Temuan (F1-09.1, 2026-12-26): kode v1.6 berperilaku seperti (b). Mulai, simpan jawaban, dan submit menambahkan total tambahan waktu ke batas jendela sesi.
- Jawaban: (b) — pemilik produk, 2026-12-26.

## Q-002 · ANSWERED · 2026-12-17
- Tugas: F0-18, F0-25
- Dokumen: TASKLIST.md §1; ARCHITECTURE-BACKEND.md §4 (`PLATFORM_CONSOLE_HOST`); ARCHITECTURE-FRONTEND.md §4
- Pertanyaan: Host konsol platform (`PLATFORM_CONSOLE_HOST`), misalnya `admin.goschool.id`?
- Dampak bila salah: (tidak tercatat di TASKLIST §1)
- Opsi yang terlihat: (a) `admin.goschool.id`; (b) host lain.
- Jawaban: (a). `PLATFORM_CONSOLE_HOST` = `admin.goschool.id`.

## Q-003 · OPEN · 2026-11-30
- Tugas: F4-02
- Dokumen: TASKLIST.md §1; ARCHITECTURE-BACKEND.md §4 (`SMTP_*`)
- Pertanyaan: Penyedia email (SMTP) untuk verifikasi pendaftaran mandiri dan notifikasi admin?
- Dampak bila salah: (tidak tercatat di TASKLIST §1)
- Opsi yang terlihat: (tidak tercatat di TASKLIST §1)
- Jawaban: (diisi pemilik produk)

## Q-004 · ANSWERED · 2026-12-26
- Tugas: F1-06, F1-09, F1-12, F1-13
- Dokumen: TASKLIST.md §1; ARCHITECTURE-FRONTEND.md §18
- Pertanyaan: Lokasi repositori kode v1.6 dan izin baca untuk agen. Dibutuhkan untuk porting aturan waktu, penilaian, parser DOCX, renderer Markdown, dan `useQuestionZoom`.
- Dampak bila salah: (tidak tercatat di TASKLIST §1)
- Opsi yang terlihat: (a) folder lokal repositori GoCBT, hanya dibaca; (b) repositori GitHub `gocbt`; (c) lokasi lain; (d) tanpa kode v1.6, aturan ditulis ulang dari PRD.
- Jawaban: (a) — pemilik produk, 2026-12-26. Aturan hasil porting boleh masuk ke repositori ini.
- Catatan: v1.6.0 tidak punya commit sendiri. Acuan porting adalah commit `bddbeec` (v1.7.0, memuat v1.2.0–v1.6.0), bukan HEAD (v1.11.3); perubahan setelah v1.6.0 menurut CHANGELOG tidak ikut diporting.

## Q-005 · OPEN · 2026-11-30
- Tugas: S-03, S-07, F4-06
- Dokumen: TASKLIST.md §1, §2
- Pertanyaan: Spesifikasi perangkat keras yang tersedia untuk uji beban S-03 dan produksi (jumlah host, CPU, RAM, disk)?
- Dampak bila salah: (tidak tercatat di TASKLIST §1)
- Opsi yang terlihat: (tidak tercatat di TASKLIST §1)
- Catatan 2026-12-29 (pemilik produk): server belum ada. G1 dikecualikan agar Fase 2 bisa dimulai (TASKLIST §0); S-03 dan F1-16.1 tetap wajib sebelum rilis ke sekolah. Pertanyaan tetap terbuka sampai spesifikasinya ada.
- Jawaban: (diisi pemilik produk)

## Q-006 · ANSWERED · 2026-11-30
- Tugas: F0-12
- Dokumen: TASKLIST.md §1; PRD 3.2
- Pertanyaan: Konfirmasi peran baru *Koordinator Kurikulum* (PRD 3.2) dipertahankan atau dihapus.
- Dampak bila salah: (tidak tercatat di TASKLIST §1)
- Opsi yang terlihat: (a) dipertahankan, (b) dihapus.
- Jawaban: (a). Peran Koordinator Kurikulum dipertahankan.

## Q-007 · ANSWERED · 2026-12-02
- Tugas: F0-02
- Dokumen: TASKLIST.md F0-02 (platform CI tidak disebut di dokumen kontrak)
- Pertanyaan: Platform CI apa yang dipakai?
- Dampak bila salah: pemeriksaan DoD tidak berjalan otomatis pada PR, atau harus dipindah ke platform lain.
- Opsi yang terlihat: (a) GitHub Actions (repo sudah di GitHub), (b) platform lain.
- Jawaban: (a) GitHub Actions.

## Q-008 · ANSWERED · 2026-12-02
- Tugas: F0-02
- Dokumen: PRD 10.2 (`cargo deny`); daftar lisensi yang diizinkan tidak disebut
- Pertanyaan: Lisensi dependensi apa saja yang diizinkan oleh `cargo deny`?
- Dampak bila salah: dependensi berlisensi copyleft masuk ke produk SaaS tanpa keputusan hukum, atau dependensi sah ditolak.
- Opsi yang terlihat: (a) hanya permisif: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, CC0-1.0; copyleft ditolak sampai ada keputusan terpisah, (b) daftar lain.
- Jawaban: (a).

## Q-009 · ANSWERED · 2026-12-02
- Tugas: F0-02
- Dokumen: PRD 10.2 (SBOM per rilis); TASKLIST.md F0-02 (SBOM per build); BE §19.4
- Pertanyaan: Tool dan format SBOM apa yang dipakai?
- Dampak bila salah: SBOM tidak dapat dibaca alat audit yang dipakai sekolah atau auditor.
- Opsi yang terlihat: (a) `syft` lewat `anchore/sbom-action`, format CycloneDX JSON, artefak di setiap run CI (per build mencakup per rilis), (b) lainnya.
- Jawaban: (a).

## Q-010 · ANSWERED · 2026-12-02
- Tugas: F0-08
- Dokumen: ARCHITECTURE-BACKEND.md §7.1–7.2; AGENT.md §2 (teks antarmuka tidak boleh dikarang)
- Pertanyaan: Apa teks pesan `id` dan `en` untuk setiap kode galat?
- Dampak bila salah: siswa atau staf mendapat pesan yang menyesatkan saat login, ujian, atau administrasi.
- Opsi yang terlihat: (a) teks usulan agen berdasarkan kolom "Arti" PRD bagian 8, tanpa angka yang dapat dikonfigurasi, (b) teks dari pemilik produk.
- Jawaban: (a) disetujui apa adanya. Teks ada di `crates/api/src/error/messages.rs`.

## Q-011 · ANSWERED · 2026-12-02
- Tugas: F0-08
- Dokumen: ARCHITECTURE-BACKEND.md §7.1 dan §3 (konflik `anyhow`); §7.2 (tanpa kode untuk 500 dan 410)
- Pertanyaan: Bagaimana bentuk `AppError` agar semua kode §7.2 terwakili, tanpa `anyhow` di lapisan inti, dan kode apa untuk 500 dan 410?
- Dampak bila salah: kode galat tidak konsisten dengan status HTTP, atau aturan dependensi BE §3 dilanggar.
- Opsi yang terlihat: (a) satu variant berkode datar, (b) variant §7.1 dipertahankan dengan enum kode per variant.
- Jawaban: (b), dengan `Internal(Box<dyn Error + Send + Sync>)` serta kode baru `internal_error` (500) dan `tenant_terminated` (410). Dicatat di ADR-0001 (Accepted).

## Q-012 · ANSWERED · 2026-12-02
- Tugas: F0-21
- Dokumen: ARCHITECTURE-BACKEND.md §16 (metrik) dan §4 (variabel lingkungan)
- Pertanyaan: Di alamat dan port mana metrik Prometheus disajikan?
- Dampak bila salah: metrik internal (label tenant, rute) terbuka ke publik, atau Prometheus tidak bisa mengambil metrik.
- Opsi yang terlihat: (a) listener terpisah dari `METRICS_LISTEN_ADDR`, bawaan `127.0.0.1:9464`; (b) rute `/metrics` di router API publik.
- Jawaban: (a). `METRICS_LISTEN_ADDR` ditambahkan ke `shared::config` di F0-09.

## Q-013 · ANSWERED · 2026-12-02
- Tugas: F0-21
- Dokumen: ARCHITECTURE-BACKEND.md §3 (dependensi) dan §4 (`OTEL_EXPORTER_OTLP_ENDPOINT`)
- Pertanyaan: Bolehkan `opentelemetry` dan `opentelemetry_sdk`, yang tidak ada di BE §3 tetapi dibutuhkan `opentelemetry-otlp` dan `tracing-opentelemetry`? Transport OTLP apa yang dipakai?
- Dampak bila salah: aturan dependensi BE §3 dilanggar, atau trace tidak sampai ke kolektor.
- Opsi yang terlihat: (a) izinkan kedua crate, transport HTTP/protobuf; (b) izinkan kedua crate, transport gRPC (`tonic`); (c) tunda trace OTLP.
- Jawaban: (a). Dicatat di ADR-0002 (Accepted).

## Q-014 · ANSWERED · 2026-12-02
- Tugas: F0-21
- Dokumen: ARCHITECTURE-BACKEND.md §4 (variabel lingkungan) dan §16
- Pertanyaan: Variabel apa yang mengatur level log, dan apa nilai bawaannya?
- Dampak bila salah: log terlalu ramai (biaya, risiko data) atau terlalu sepi saat insiden.
- Opsi yang terlihat: (a) `RUST_LOG`, bawaan `info`; (b) variabel baru khusus aplikasi.
- Jawaban: (a). `RUST_LOG` ditambahkan ke `shared::config` di F0-09.

## Q-015 · OPEN · 2026-12-02
- Tugas: S-04 (temuan); memengaruhi S-07 dan infrastruktur produksi F4
- Dokumen: ARCHITECTURE-BACKEND.md §19.1 ("lokasi kedua: salinan backup terenkripsi"); PRD 10.4 (hanya merinci backup PostgreSQL); TASKLIST S-07 (hanya PostgreSQL); ADR-0003
- Pertanyaan: Bagaimana object storage (media soal, foto, ekspor, impor, tanda tangan) di-backup ke lokasi kedua (cara, frekuensi, enkripsi, target RPO/RTO), dan tugas mana yang memilikinya?
- Dampak bila salah: replikasi 2 node bukan backup. Penghapusan, kerusakan, atau ransomware ikut tereplikasi ke kedua node, sehingga file tenant bisa hilang permanen. Pemulihan satu tenant (PRD 10.4) juga membutuhkan file di prefix `tenants/{tenant_id}/`.
- Opsi yang terlihat: (a) masukkan ke cakupan S-07 (HA dan backup) dengan target RPO/RTO sendiri untuk file; (b) tugas baru di F4.
- Jawaban: (diisi pemilik produk)

## Q-016 · APPLIED · 2026-12-02
- Tugas: F0-03, F0-05
- Dokumen: TASKLIST.md F0-03 ("seed 2 tenant sintetis"), F0-04, F0-05
- Pertanyaan: Bagaimana F0-03 men-seed 2 tenant sintetis, padahal tabel `tenants` baru dibuat di F0-05 (F0-03 → F0-04 → F0-05)?
- Dampak bila salah: F0-03 harus mengarang skema `tenants` sebelum F0-05, atau kriteria selesainya tidak bisa dipenuhi.
- Opsi yang terlihat: (a) F0-03 menyediakan `make dev-seed` yang menjalankan file seed SQL (masih kosong), dan F0-05 mengisi seed 2 tenant; (b) kriteria seed dihapus dari F0-03 dan sepenuhnya pindah ke F0-05; (c) F0-03 `BLOCKED` sampai TASKLIST direvisi.
- Jawaban: (a). Kriteria F0-03 dan F0-05 di TASKLIST.md disesuaikan di PR F0-03.

## Q-017 · ANSWERED · 2026-12-02
- Tugas: F0-03; memengaruhi S-07 dan infrastruktur produksi F4
- Dokumen: PRD 5 (baris Database: "PostgreSQL (17/18)")
- Pertanyaan: Versi mayor PostgreSQL mana yang dipakai?
- Dampak bila salah: lingkungan dev dan produksi berbeda versi, atau upgrade mayor tak terencana.
- Opsi yang terlihat: (a) PostgreSQL 18; (b) PostgreSQL 17.
- Jawaban: (a) PostgreSQL 18, untuk dev dan produksi. Dipakai di lingkungan dev F0-03.

## Q-018 · APPLIED · 2026-12-03
- Tugas: F0-04; memengaruhi runbook deploy F4
- Dokumen: ARCHITECTURE-BACKEND.md §5.1, §4 (`DATABASE_*_URL`)
- Pertanyaan: Siapa yang membuat role database (butuh superuser) dan mengisi password-nya, padahal `ezcbt-migrator` login sebagai `ezcbt_migrator` yang harus sudah ada?
- Dampak bila salah: migrator tidak bisa login di instalasi baru, atau dibutuhkan kredensial superuser di aplikasi.
- Opsi yang terlihat: (a) skrip SQL bootstrap yang aman diulang, dijalankan sekali oleh operator sebagai superuser; password diisi lewat `ALTER ROLE`; (b) subperintah `ezcbt-migrator bootstrap` dengan URL superuser (variabel lingkungan baru, perlu ADR).
- Jawaban: (a). Di lingkungan dev, `make dev-up` menjalankan skrip dan mengisi password.

## Q-019 · ANSWERED · 2026-12-03
- Tugas: F0-04; memengaruhi templat tabel tenant (BE §5.3, F0-07) dan setiap migrasi tabel
- Dokumen: ARCHITECTURE-BACKEND.md §5.1 (hak per role, `ALTER DEFAULT PRIVILEGES`), §5.5
- Pertanyaan: Apa yang diberikan `ALTER DEFAULT PRIVILEGES`, padahal hak tiap role berbeda per jenis tabel (tenant, platform, `jobs`)?
- Dampak bila salah: DML bawaan ke `ezcbt_app` membuatnya bisa menulis tabel platform tanpa RLS bila pencabutan terlupa.
- Opsi yang terlihat: (a) tertutup: default privileges mencabut hak `PUBLIC` dan tidak memberi DML; setiap migrasi memberi `GRANT` eksplisit; (b) terbuka: DML bawaan ke `ezcbt_app`, dicabut di migrasi tabel platform.
- Jawaban: (a). Templat tabel tenant (BE §5.3) ditambah `GRANT SELECT, INSERT, UPDATE, DELETE … TO ezcbt_app` saat dibuat di F0-07.

## Q-020 · ANSWERED · 2026-12-03
- Tugas: F0-04; memengaruhi pemeriksaan supply chain CI (F0-02)
- Dokumen: ARCHITECTURE-BACKEND.md §3 (`testcontainers`), AGENT.md §5, `.agents/rules/20-database.md`
- Pertanyaan: `testcontainers` 0.28 (dev-dependency) menarik `astral-tokio-tar` (RUSTSEC-2026-0440) dan `chrono` lewat `bollard` → `serde_with` (RUSTSEC-2026-0543), keduanya *unmaintained* tanpa pembaruan, sehingga `cargo audit --deny warnings` gagal. Apa jalan keluarnya?
- Dampak bila salah: CI merah untuk semua PR, atau tes repository kehilangan PostgreSQL asli.
- Opsi yang terlihat: (a) kecualikan kedua ID secara eksplisit di `.cargo/audit.toml` dan `deny.toml`; (b) tes tanpa testcontainers (perlu ADR); (c) F0-04 `BLOCKED`.
- Jawaban: (a). Hanya dua ID itu, dengan alasan; kerentanan tetap ditolak. Ditinjau ulang setiap pembaruan dependensi bulanan.

## Q-021 · APPLIED · 2026-12-03
- Tugas: F0-05; memengaruhi F0-18, F0-22, PLT-10
- Dokumen: TASKLIST.md F0-05; ARCHITECTURE-BACKEND.md §5.5 (hanya kolom `tenants`); PRD 8
- Pertanyaan: Kolom `organizations`, `tenant_domains`, `plans`, `subscriptions`, `platform_users`, `platform_audit_logs`, dan `impersonation_sessions` tidak tertulis. Apa ruang lingkup F0-05?
- Dampak bila salah: skema dirancang tanpa pemakai lalu harus diubah, atau kolom dikarang tanpa persetujuan.
- Opsi yang terlihat: (a) F0-05 membuat tabel yang dibutuhkan sekarang (`tenants`, `tenant_domains`, `plans`, `organizations` minimal, `tenant_settings`) dengan kolom usulan yang disetujui di rencana; `subscriptions` pindah ke PLT-10, `platform_users` dan `impersonation_sessions` ke F0-18, `platform_audit_logs` ke F0-22; (b) kesembilan tabel dengan kolom usulan; (c) F0-05 `BLOCKED` sampai spesifikasi ditulis.
- Jawaban: (a). Kolom usulan dikunci lewat persetujuan rencana F0-05; TASKLIST disesuaikan di PR F0-05.

## Q-022 · ANSWERED · 2026-12-03
- Tugas: F0-05; memengaruhi `TenantSettingsPort`
- Dokumen: PRD 8 (`tenants.settings jsonb`); ARCHITECTURE-BACKEND.md §4 dan TASKLIST.md F0-05 (`tenant_settings`)
- Pertanyaan: Pengaturan tenant disimpan di `tenants.settings jsonb` (PRD 8) atau di `tenant_settings` (BE §4, TASKLIST)?
- Dampak bila salah: validasi dan nilai bawaan tersebar di aplikasi, atau dokumen saling bertentangan.
- Opsi yang terlihat: (a) tabel `tenant_settings`, satu baris per tenant, kolom bertipe dengan bawaan dan CHECK, RLS templat BE §5.3; (b) `tenants.settings jsonb`.
- Jawaban: (a). Baris PRD 8 "`settings jsonb`" tidak berlaku; diperbaiki saat PRD direvisi.

## Q-023 · APPLIED · 2026-12-03
- Tugas: F0-05, F0-09
- Dokumen: ARCHITECTURE-BACKEND.md §5.5 (`dek_wrapped`, `dek_kek_version`), §8.6; TASKLIST.md (F0-09 bergantung pada F0-05)
- Pertanyaan: DEK tenant baru dibuat oleh modul enkripsi F0-09, padahal F0-09 bergantung pada F0-05. Apakah `dek_wrapped` wajib sejak F0-05?
- Dampak bila salah: tenant tanpa kunci enkripsi, atau data tiruan di seed dan tes.
- Opsi yang terlihat: (a) nullable dulu, F0-09 menambah `NOT NULL`; (b) `NOT NULL` sejak F0-05, seed dan tes memakai nilai tiruan sampai F0-09.
- Jawaban: (b). Seed dev dan tes memakai DEK tiruan dengan `dek_kek_version = 0`; F0-09 mengganti DEK tenant seed dev.

## Q-024 · APPLIED · 2026-12-03
- Tugas: F0-09; memengaruhi `rewrap_deks` (BE §12)
- Dokumen: ARCHITECTURE-BACKEND.md §4 (`EZCBT_KEK_CURRENT`, `EZCBT_KEK_<versi>`), §8.6 (`tenants.dek_kek_version`)
- Pertanyaan: Dari mana nomor versi KEK aktif dibaca, padahal §8.6 menyimpannya di `dek_kek_version`?
- Dampak bila salah: DEK dibungkus dengan versi yang salah sehingga tidak bisa dibuka setelah rotasi.
- Opsi yang terlihat: (a) variabel baru `EZCBT_KEK_CURRENT_VERSION`; (b) versi di dalam nilai (`<versi>:<base64>`); (c) F0-09 `BLOCKED`.
- Jawaban: (a). Bilangan bulat ≥ 1, wajib; versi 0 khusus DEK tiruan (Q-023). KEK lama tetap `EZCBT_KEK_<versi>`.

## Q-025 · APPLIED · 2026-12-03
- Tugas: F0-09
- Dokumen: ARCHITECTURE-BACKEND.md §3 (daftar dependensi), §4 (KEK "32 byte base64")
- Pertanyaan: Bagaimana KEK base64 di-decode, padahal crate `base64` tidak ada di BE §3?
- Dampak bila salah: dependensi tanpa ADR, atau decoder buatan sendiri di jalur kunci.
- Opsi yang terlihat: (a) crate `base64` dengan ADR; (b) decoder sendiri; (c) KEK hex (revisi BE §4).
- Jawaban: (a). Dicatat di ADR-0004.

## Q-026 · APPLIED · 2026-12-03
- Tugas: F0-09; memengaruhi F0-18, F0-25
- Dokumen: ARCHITECTURE-BACKEND.md §4 (`PLATFORM_CONSOLE_HOST` wajib); Q-002 (OPEN)
- Pertanyaan: Apakah `shared::config` mewajibkan `PLATFORM_CONSOLE_HOST`, padahal nilainya menunggu Q-002?
- Dampak bila salah: proses tidak bisa jalan tanpa nilai yang belum diputuskan, atau konsol platform berjalan tanpa host.
- Opsi yang terlihat: (a) opsional sampai F0-18; (b) wajib sekarang dengan nilai sementara.
- Jawaban: (a). F0-18 menjadikannya wajib setelah Q-002 dijawab. `SMTP_*` (wajib di F4) juga belum dibaca.

## Q-027 · APPLIED · 2026-12-03
- Tugas: F0-09; lanjutan Q-023
- Dokumen: ARCHITECTURE-BACKEND.md §8.6; Q-023
- Pertanyaan: Lewat apa DEK tiruan seed dev diganti, padahal DEK asli dibungkus KEK lokal yang acak per mesin?
- Dampak bila salah: data seed dienkripsi dengan DEK yang tidak bisa dibuka, atau KEK dev ikut di-commit.
- Opsi yang terlihat: (a) perintah `ezcbt-migrator dev-deks`, hanya saat `EZCBT_ENV=development`; (b) perintah xtask; (c) tunda ke pemakai pertama.
- Jawaban: (a). `make dev-seed` memanggilnya setelah file SQL; `dev/up.sh` membuat KEK acak di `dev/.env`.

## Q-028 · ANSWERED · 2026-12-03

- Tugas: F0-10; memengaruhi F0-11, F0-12, F0-22, MST-01

- Dokumen: PRD 8 (baris Identitas: `users(tenant_id, username)` unik, `role`, `password_hash`); ARCHITECTURE-BACKEND.md §5.7 (`idp_issuer`, `idp_subject`), §8.3 (hash refresh token dan `revoked_at` di `sessions`), §8.5 (`login_attempts`), §9.3 (peran lewat `user_role_assignments`)

- Pertanyaan: Kolom `users`, `sessions`, dan `login_attempts` hanya tertulis sebagian, dan `users.role` (PRD 8) bertentangan dengan peran berbasis penugasan (BE §9.3). Apa ruang lingkup kolom F0-10?

- Dampak bila salah: skema identitas harus diubah setelah data siswa masuk, atau ada dua sumber peran yang bisa tidak sinkron sehingga keputusan izin salah.

- Opsi yang terlihat: (a) kolom usulan dikunci lewat persetujuan rencana F0-10 (seperti Q-021), **tanpa** `users.role`; diganti `users.kind` (`staff` | `student`) untuk cabang siswa di BE §8.1 langkah 5, sedangkan peran hanya dari `user_role_assignments` (F0-12); (b) sama dengan (a) tetapi `users.role` dipertahankan seperti v1.x; (c) F0-10 `BLOCKED` sampai kolom dirinci di BE.

- Jawaban: (b). Kolom usulan dikunci lewat persetujuan rencana F0-10; `users.role` dipertahankan seperti v1.x di samping `user_role_assignments` (F0-12).

## Q-029 · ANSWERED · 2026-12-03

- Tugas: F0-10; memengaruhi F1/F2 (anti-cheat)

- Dokumen: ARCHITECTURE-BACKEND.md §8.1 langkah 4 ("nonaktif / diblokir pelanggaran → `account_blocked_violation`"), §7.2; PRD AUTH-01, AUTH-04, AC-02, MST-01; ARCHITECTURE-FRONTEND.md (status `diblokir` → kembali ke dashboard)

- Pertanyaan: Kapan login dijawab `account_blocked_violation`, dan kode apa untuk akun yang dinonaktifkan? Status `diblokir` di AC-02/AUTH-04 adalah status peserta ujian yang tetap login, sedangkan BE §8.1 menolak login.

- Dampak bila salah: siswa yang diblokir di satu ujian tidak bisa login untuk ujian lain atau untuk minta buka blokir, atau akun staf yang dinonaktifkan menerima pesan "diblokir karena pelanggaran ujian" yang menyesatkan.

- Opsi yang terlihat: (a) persis BE §8.1: `users.status` (`active` | `inactive` | `blocked_violation`), dua status terakhir dijawab `account_blocked_violation`; yang mengisi `blocked_violation` diputuskan di F1/F2, status peserta ujian tidak memengaruhi login; (b) sama dengan (a), tetapi akun `inactive` dijawab `invalid_credentials`, sehingga pesan pelanggaran hanya muncul untuk blokir pelanggaran; (c) ditunda sampai kode v1.6 terbaca (Q-004), F0-10 tanpa pemeriksaan status akun.

- Jawaban: (b). `users.status` (`active` | `inactive` | `blocked_violation`); `blocked_violation` → `account_blocked_violation`, `inactive` → `invalid_credentials`. Yang mengisi `blocked_violation` diputuskan di F1/F2; status peserta ujian tidak memengaruhi login.

## Q-030 · ANSWERED · 2026-12-03

- Tugas: F0-10

- Dokumen: ARCHITECTURE-BACKEND.md §8.2 (parameter argon2id "dari konfigurasi", semaphore per proses), §4 (variabel tidak tercantum)

- Pertanyaan: Variabel lingkungan apa yang mengatur parameter argon2id dan jumlah verifikasi hash yang boleh berjalan bersamaan?

- Dampak bila salah: parameter tidak bisa disetel saat lonjakan login 3.000/60 detik (PRD 10.1), atau server kehabisan memori karena terlalu banyak hash berjalan bersamaan.

- Opsi yang terlihat: (a) `PASSWORD_HASH_MEMORY_KIB` (bawaan 19456), `PASSWORD_HASH_ITERATIONS` (2), `PASSWORD_HASH_PARALLELISM` (1), `PASSWORD_HASH_MAX_CONCURRENT` (bawaan jumlah CPU); (b) konstanta baseline OWASP tanpa variabel, BE §8.2 direvisi; (c) hanya parameter argon2 lewat variabel, semaphore konstanta jumlah CPU.

- Jawaban: (a). `PASSWORD_HASH_MEMORY_KIB` (19456), `PASSWORD_HASH_ITERATIONS` (2), `PASSWORD_HASH_PARALLELISM` (1), `PASSWORD_HASH_MAX_CONCURRENT` (jumlah CPU), dibaca `shared::config` di F0-10.

## Q-031 · ANSWERED · 2026-12-03

- Tugas: F0-10, F0-06

- Dokumen: TASKLIST.md F0-10 (dependensi F0-07, F0-08, F0-09); ARCHITECTURE-BACKEND.md §8.1 langkah 1 (`TenantResolver`, milik F0-06)

- Pertanyaan: Login memerlukan `TenantResolver` dari F0-06, yang bukan dependensi F0-10. Apakah F0-06 dikerjakan lebih dulu, atau F0-10 tanpa lapisan HTTP?

- Dampak bila salah: endpoint login dibuat dengan cara menentukan tenant sementara yang bisa tertinggal di produksi (tenant harus dari host, PRD 9), atau F0-10 dinyatakan selesai tanpa endpoint yang bisa dipakai.

- Opsi yang terlihat: (a) F0-06 ditambahkan sebagai dependensi F0-10 dan dikerjakan lebih dulu; F0-10 mencakup `POST /auth/login`, `POST /auth/refresh`, `POST /auth/logout` beserta cookie refresh; (b) F0-10 hanya use case dan adapter (tes di tingkat use case); rute HTTP pindah ke tugas baru setelah F0-06.

- Jawaban: (a). F0-06 ditambahkan sebagai dependensi F0-10 di TASKLIST.md; F0-10 mencakup `POST /auth/login`, `POST /auth/refresh`, `POST /auth/logout` beserta cookie refresh.

## Q-032 · ANSWERED · 2026-12-03

- Tugas: F0-06; memengaruhi F0-18 (ubah status/domain tenant) dan SET-* (ubah pengaturan)

- Dokumen: ARCHITECTURE-BACKEND.md §5.2 langkah 4 (cache `host:{host}` → `tenant_id`) dan struct `TenantCtx` (`status`, `timezone`, `settings_version`); PRD 4.3, 10.1

- Pertanyaan: Apa isi cache Dragonfly `host:{host}`, padahal `TenantCtx` setiap request juga membutuhkan `status`, `timezone`, dan `settings_version` (yang terakhir hanya terbaca lewat `TenantTx`)?

- Dampak bila salah: setiap request, termasuk simpan jawaban 10.000 peserta, menambah 2–3 round trip database sehingga target p95 PRD 10.1 terancam; atau penangguhan dan pengakhiran tenant baru berlaku setelah TTL cache habis.

- Opsi yang terlihat: (a) persis BE: cache hanya `tenant_id`, lalu setiap request membaca `tenants` dan `tenant_settings.version` dari database; (b) cache berisi `{tenant_id, status, timezone, settings_version}` dengan TTL yang sama; database hanya dibaca saat cache kosong, dan tugas yang mengubah status, domain, atau pengaturan tenant wajib menghapus kunci cache-nya; (c) seperti (a), tetapi `settings_version` belum dimasukkan ke `TenantCtx` sampai `TenantSettingsPort` dibuat.

- Jawaban: (b). Cache `host:{host}` berisi `{tenant_id, status, timezone, settings_version}` dengan TTL `TENANT_HOST_CACHE_TTL_SECS`; tugas yang mengubah status, domain, atau pengaturan tenant wajib menghapus kunci cache-nya.

## Q-033 · ANSWERED · 2026-12-03

- Tugas: F0-06; memengaruhi SET-01, SET-07, F0-23

- Dokumen: ARCHITECTURE-BACKEND.md §5.2 (`bootstrap` memuat logo tenant); ARCHITECTURE-FRONTEND.md §4; PRD SET-01, SET-07; skema F0-05 (tidak ada kolom logo)

- Pertanyaan: `GET /bootstrap` harus memuat logo tenant, tetapi belum ada kolom atau penyimpanan logo. Bagaimana F0-06 menanganinya?

- Dampak bila salah: kolom logo dikarang tanpa rancangan penyimpanan file (BE §14), atau kontrak `bootstrap` berubah saat frontend sudah memakainya.

- Opsi yang terlihat: (a) field `logo_url` selalu `null` sampai SET-01/SET-07 menambahkan logo, sehingga bentuk respons tetap; (b) field logo belum ada di respons dan ditambahkan oleh tugas SET-01/SET-07.

- Jawaban: (a). `logo_url` selalu `null` sampai SET-01/SET-07 menambahkan logo.

## Q-034 · ANSWERED · 2026-12-03

- Tugas: F0-06; memengaruhi `dev/`, deployment F4

- Dokumen: ARCHITECTURE-BACKEND.md §4 (tidak ada variabel alamat server API); Q-012 (`METRICS_LISTEN_ADDR` sebagai preseden)

- Pertanyaan: Di alamat dan port mana `ezcbt-api` melayani REST dan WebSocket?

- Dampak bila salah: server tidak bisa dijangkau reverse proxy, atau terbuka langsung ke internet tanpa proxy dan TLS.

- Opsi yang terlihat: (a) variabel `API_LISTEN_ADDR`, bawaan `127.0.0.1:8080` (reverse proxy di host yang sama; produksi mengatur alamat lain bila perlu); (b) bawaan `0.0.0.0:8080`; (c) variabel wajib tanpa bawaan.

- Jawaban: (a). `API_LISTEN_ADDR`, bawaan `127.0.0.1:8080`, dibaca `shared::config` di F0-06.

## Q-035 · ANSWERED · 2026-12-03

- Tugas: F0-06; memengaruhi semua pemakai Dragonfly berikutnya (rate limit login F0-10, cache izin F0-14, WebSocket F2)

- Dokumen: ARCHITECTURE-BACKEND.md §4 (tidak ada variabel batas waktu Dragonfly), §5.2 langkah 4, §10 ("Dragonfly tidak tersedia → hitung langsung dari PostgreSQL"), §8 (rate limit login jatuh ke PostgreSQL)

- Pertanyaan: Berapa lama perintah ke Dragonfly ditunggu sebelum dianggap gagal dan request jatuh ke PostgreSQL?

- Dampak bila salah: tes F0-06 menunjukkan koneksi Dragonfly yang setengah terbuka (jaringan putus tanpa koneksi ditutup) membuat perintah menunggu tanpa batas; tanpa batas waktu, setiap request tenant, termasuk simpan jawaban, menggantung selama Dragonfly bermasalah. Batas yang terlalu pendek membuat cache sering terlewati dan beban PostgreSQL naik.

- Opsi yang terlihat: (a) variabel `DRAGONFLY_COMMAND_TIMEOUT_MS`, bawaan `100`; (b) variabel yang sama, bawaan `500`; (c) nilai tetap di kode tanpa variabel (sebutkan angkanya).

- Jawaban: (b). Variabel `DRAGONFLY_COMMAND_TIMEOUT_MS`, bawaan `500`, dibaca `shared::config` di F0-06; perintah yang melewati batas dianggap gagal dan request jatuh ke PostgreSQL.

## Q-036 · ANSWERED · 2026-12-03

- Tugas: F0-10; memengaruhi F0-23, F0-24 (klien API dan halaman login)

- Dokumen: PRD 9 (`POST /auth/login` dengan `device_id`, `device_label`, `request_reset`, `auto_retry`); ARCHITECTURE-BACKEND.md §8.1, §8.3; ARCHITECTURE-FRONTEND.md §8 (access token hanya di memori, refresh saat aplikasi dimuat). Bentuk body respons login dan refresh tidak tertulis.

- Pertanyaan: Apa isi body respons `POST /auth/login` dan `POST /auth/refresh`?

- Dampak bila salah: kontrak API berubah setelah frontend dan klien hasil generate memakainya, atau frontend tidak tahu peran pengguna setelah refresh saat aplikasi dimuat sehingga harus menebak halaman awal.

- Opsi yang terlihat: (a) keduanya `{access_token, token_type: "Bearer", expires_in, user: {id, username, role}}`, refresh token hanya di cookie; (b) keduanya `{access_token, token_type: "Bearer", expires_in}`, data pengguna menunggu `GET /auth/me` di tugas lain. Pada kedua opsi, request login menerima `username`, `password`, `device_id`, `device_label`, `request_reset`, `auto_retry`; dua field terakhir diterima tetapi baru dipakai di F0-11.

- Jawaban: (a). Login dan refresh menjawab `{access_token, token_type: "Bearer", expires_in, user: {id, username, role}}`; refresh token hanya di cookie. Request login menerima `username`, `password`, `device_id`, `device_label`, `request_reset`, `auto_retry`; dua field terakhir baru dipakai di F0-11.

## Q-037 · ANSWERED · 2026-12-03

- Tugas: F0-10; memengaruhi F0-12, migrasi data v1.6

- Dokumen: Q-028 (jawaban (b): `users.role` dipertahankan seperti v1.x); PRD 3.1 (peran sistem); Q-004 (kode v1.6 belum dapat dibaca, sehingga nilai `role` v1.x tidak diketahui); ARCHITECTURE-BACKEND.md §8.1 langkah 5 ("bila siswa")

- Pertanyaan: Nilai apa yang boleh diisi di `users.role`?

- Dampak bila salah: migrasi akun dari v1.6 gagal atau salah memetakan peran, atau login salah membedakan siswa dari staf sehingga aturan satu perangkat (F0-11) diterapkan ke akun yang keliru.

- Opsi yang terlihat: (a) kode peran PRD 3.1 dengan `CHECK`: `admin_sekolah`, `operator`, `koordinator_kurikulum`, `guru`, `proktor`, `pengawas`, `siswa`; (b) `text` tanpa `CHECK`; F0-10 hanya menafsirkan `siswa`, daftar nilai ditetapkan saat kode v1.6 terbaca (Q-004).

- Jawaban: (a). `users.role` dengan `CHECK`: `admin_sekolah`, `operator`, `koordinator_kurikulum`, `guru`, `proktor`, `pengawas`, `siswa`.

## Q-038 · ANSWERED · 2026-12-03

- Tugas: F0-10; memengaruhi F0-11 dan tugas buka kunci akun (`POST /admin/users/unlock`)

- Dokumen: PRD AUTH-02 ("5 kali salah password mengunci akun 15 menit"); ARCHITECTURE-BACKEND.md §8.5 (`t:{tid}:rl:login:{username}`, "batas bawaan", cadangan `login_attempts`), §4 (tidak ada variabel untuk batas ini)

- Pertanyaan: Dalam jendela waktu berapa 5 kegagalan dihitung, apakah login sukses mereset hitungan, dan apakah 5 / 15 menit dapat dikonfigurasi?

- Dampak bila salah: siswa terkunci saat ujian karena salah ketik yang tersebar sepanjang hari, atau penyerang dapat menebak password tanpa pernah terkunci dengan menyelipkan login sukses.

- Opsi yang terlihat: (a) kegagalan dihitung per username (juga username yang tidak ada) dalam 15 menit sejak kegagalan pertama; kegagalan ke-5 mengunci 15 menit sejak saat itu; login sukses menghapus hitungan; selama terkunci, password benar pun dijawab `account_locked`; angka tetap di kode; (b) sama dengan (a), tetapi angka dari variabel `LOGIN_MAX_FAILURES` (bawaan `5`) dan `LOGIN_LOCK_SECS` (bawaan `900`).

- Jawaban: (a). Kegagalan dihitung per username (juga username yang tidak ada) dalam 15 menit sejak kegagalan pertama; kegagalan ke-5 mengunci 15 menit sejak saat itu; login sukses menghapus hitungan; selama terkunci, password benar pun dijawab `account_locked`; angka 5 dan 15 menit tetap di kode.

## Q-039 · ANSWERED · 2026-12-03

- Tugas: F0-10

- Dokumen: ARCHITECTURE-BACKEND.md §8.3 (tabel klaim tanpa ID token unik; refresh token dirotasi dan hash-nya disimpan di `sessions`; pemakaian ulang mencabut sesi)

- Pertanyaan: Bolehkah refresh token membawa klaim `jti` (UUID acak) di luar tabel klaim BE §8.3?

- Dampak bila salah: dua rotasi untuk sesi yang sama dalam detik yang sama menghasilkan token dan hash yang identik, sehingga token lama masih diterima dan pemakaian ulang tidak terdeteksi.

- Opsi yang terlihat: (a) refresh token membawa `jti` UUID v4, access token tidak berubah; (b) tanpa klaim baru, risiko token kembar dalam detik yang sama diterima.

- Jawaban: (a). Refresh token membawa klaim `jti` (UUID v4); access token tidak berubah.

## Q-040 · ANSWERED · 2026-12-04

- Tugas: F0-11 (temuan S-02, ADR-0007)

- Dokumen: ARCHITECTURE-BACKEND.md §8.4 (`SessionRegistry.claim` sebagai skrip Lua di Dragonfly), §8.5 (hanya rate limit login yang punya cadangan PostgreSQL); PRD 7.4 "Ketersediaan Dragonfly" (hanya simpan jawaban dan submit yang diatur tetap berjalan)

- Pertanyaan: Saat Dragonfly tidak tersedia, apa yang terjadi pada login siswa yang membutuhkan `claim` (satu perangkat aktif)?

- Dampak bila salah: di S-02, selama Dragonfly mati ~7 detik setiap `claim` gagal. Bila login ditolak, siswa yang terputus tidak bisa masuk lagi sampai Dragonfly pulih (failover replika, atau restart). Bila login diterima tanpa `claim`, satu akun bisa aktif di dua perangkat selama gangguan, dan aturan PRD AUTH-03 tidak ditegakkan.

- Opsi yang terlihat: (a) gagal tertutup: login siswa ditolak sampai Dragonfly pulih (login staf tidak memakai `claim`); (b) gagal terbuka: login diterima tanpa pemeriksaan satu perangkat, sesi tercatat di PostgreSQL; (c) cadangan PostgreSQL: satu perangkat ditegakkan lewat tabel `sessions` dengan kunci baris per user, lebih lambat dan perlu desain di F0-11.

- Jawaban: (a). Gagal tertutup: selama Dragonfly tidak tersedia, login siswa ditolak sampai Dragonfly pulih, agar AUTH-03 (satu perangkat aktif) selalu ditegakkan. Login staf tidak memakai `claim` dan tidak terdampak.

## Q-041 · ANSWERED · 2026-12-05

- Tugas: F0-11

- Dokumen: TASKLIST.md F0-11 (bergantung hanya pada F0-10 dan S-02); ARCHITECTURE-BACKEND.md §8.1 langkah 5 dan §8.4 (status "sedang ujian" dibaca dari PostgreSQL); PRD AUTH-05 ("ujian siswa hari itu"), PRD 9 (rute `POST /admin/students/:id/end-session` dan `/admin/exams/:id/device-requests` dengan izin `exams:edit`)

- Pertanyaan: Bagian F0-11 mana yang dikerjakan sekarang, padahal status peserta ujian (F1-08, F1-10), pemeriksaan izin rute (F0-14, F0-15), dan tabel ujian belum ada?

- Dampak bila salah: rute staf tanpa pemeriksaan izin membuka aksi pengawas ke semua akun; tabel `device_change_requests` tanpa rujukan ujian harus diubah lagi; atau F0-19 dan F0-24 tertahan bila seluruh F0-11 ditunda.

- Opsi yang terlihat: (a) fondasi sekarang, sisanya tugas baru di F2 setelah F1-10 dan F0-15; (b) fondasi dan tabel `device_change_requests` tanpa rujukan ujian sekarang; (c) tunda seluruh F0-11.

- Jawaban: (a). F0-11 mengerjakan skrip Lua `claim` (tiga mode), langkah 5 login siswa (`account_in_use`), pencabutan sesi lama beserta `force_logout`, penulisan presence untuk F0-19, login siswa ditolak saat Dragonfly tidak tersedia (Q-040), use case *Keluarkan sesi lama* tanpa rute, dan uji 3 node. `device_change_requests`, alur izin pindah perangkat dan reset login, serta kedua rute staf dipindah ke tugas baru F2-11.

## Q-042 · APPLIED · 2026-12-05
- Tugas: F0-11 (tindak lanjut), F0-19
- Dokumen: ARCHITECTURE-BACKEND.md §8.3 (rotasi refresh token), §8.4 (kunci `t:{tid}:session:{uid}` dengan TTL "Umur refresh token" dan skrip `claim`); PRD AUTH-03; ADR-0007 (data Dragonfly bisa hilang)
- Pertanyaan: Apa yang terjadi bila kunci `t:{tid}:session:{uid}` hilang selagi sesi siswa masih aktif? Skrip `claim` BE §8.4 hanya menolak perangkat lain bila kunci `session` ada. Kunci itu hilang dalam dua kasus: (1) TTL-nya dipasang sekali saat login, sedangkan rotasi refresh token memperpanjang `sessions.expires_at`, sehingga siswa yang terus aktif lebih dari 7 hari sejak login kehilangan kuncinya; (2) data Dragonfly hilang, misalnya restart tanpa snapshot. Kunci `presence` diisi lagi oleh heartbeat (F0-19), tetapi kunci `session` tidak.
- Dampak bila salah: selama kunci `session` tidak ada, login dari perangkat lain diterima walaupun perangkat pertama masih terhubung (AUTH-03 tidak ditegakkan). Sesi lama tetap dicabut dan menerima `force_logout`, jadi tetap hanya satu sesi aktif, tetapi siswa yang sedang mengerjakan bisa terputus oleh login dari perangkat lain.
- Opsi yang terlihat: (a) refresh ikut memperpanjang TTL kunci `session` bila `sid`-nya sama; menutup kasus (1) saja, tanpa mengubah skrip BE §8.4. (b) Bila kunci `session` tidak ada, `claim` memakai perangkat di kunci `presence`: `presence` ada dan berisi perangkat lain → `account_in_use`; menutup kasus (1) dan (2), tetapi mengubah skrip BE §8.4 (perubahan kontrak). (c) (a) dan (b) sekaligus. (d) Diterima sebagai batasan yang diketahui.
- Jawaban: (c). Refresh ikut memperpanjang TTL kunci `session` bila `sid`-nya sama, dan bila kunci `session` tidak ada, `claim` memakai perangkat di kunci `presence` (`presence` ada dan berisi perangkat lain → `account_in_use`). Opsi (b) mengubah skrip BE §8.4, sehingga dokumen kontrak diperbarui lebih dulu sebelum diterapkan di kode. Diterapkan ke ARCHITECTURE-BACKEND.md §8.4 versi 1.1 lewat ADR-0008 (Accepted 2026-12-05), termasuk `DEVICE_APPROVAL_PENDING` bila peserta sedang ujian.

## Q-043 · OPEN · 2026-12-05
- Tugas: F0-23 (`useCan`), F0-24, F0-25
- Dokumen: ARCHITECTURE-FRONTEND.md §9 (`GET /api/v1/auth/me` mengembalikan profil, peran aktif, dan izin efektif "kunci + cakupan ringkas"; `useCan(permission, scope?)`); PRD 9 (rute `GET /auth/me`); TASKLIST.md (tidak ada tugas yang menyebut `GET /auth/me`)
- Pertanyaan: Tugas mana yang membuat `GET /api/v1/auth/me`, dan bagaimana bentuk respons izin efektifnya, terutama "cakupan ringkas" yang dipakai argumen `scope` pada `useCan`?
- Dampak bila salah: menu dan tombol staf tidak bisa disembunyikan sesuai izin; bentuk `scope` yang ditebak harus diubah di semua pemanggil `useCan`.
- Opsi yang terlihat: (a) masuk F0-24 bersama halaman login dan `ActAsSwitcher`; (b) tugas backend baru setelah F0-15. Sampai dijawab, F0-23 menyediakan `useCan(permission)` dan `<CanRender perm>` yang hanya memeriksa kunci izin dari store sesi; argumen `scope` belum ada. Tidak memblokir F0-23.
- Jawaban: (diisi pemilik produk)

## Q-044 · ANSWERED · 2026-12-05
- Tugas: F0-19, F0-23 (`ws-client`)
- Dokumen: ARCHITECTURE-BACKEND.md §11.4 (amplop event `type`, `topic`, `seq`, `at`, `data`), §11.7 (frame `ping`); PRD 7 (frame klien `ping`, `subscribe`/`unsubscribe`, `ack`; `reconnect_hint`); ARCHITECTURE-FRONTEND.md §10.1
- Pertanyaan: Apa bentuk JSON frame dari klien (`ping`, `subscribe`, `unsubscribe`, `ack`) dan pesan `reconnect_hint` dari server? Dokumen hanya menyebut namanya; amplop BE §11.4 hanya untuk event.
- Dampak bila salah: klien dan gateway tidak saling mengerti; heartbeat tidak tercatat sebagai presence.
- Opsi yang terlihat: (a) frame klien memakai amplop yang sama dengan event, misalnya `{"type": "subscribe", "topic": "exam:…:staff"}`; (b) ditetapkan di `events.schema.json` saat F0-19. Sampai dijawab, `ws-client` F0-23 menerima codec dari pemanggil dan tidak menetapkan format kabel. Tidak memblokir F0-23.
- Jawaban: (a). Frame klien memakai amplop yang sama dengan event, misalnya `{"type": "subscribe", "topic": "exam:…:staff"}`; `reconnect_hint` dari server memakai amplop event yang sama.

## Q-045 · ANSWERED · 2026-12-05
- Tugas: F0-20 (`partition_maintenance`); memengaruhi semua tugas yang membuat tabel berpartisi (BE §10.4)
- Dokumen: ARCHITECTURE-BACKEND.md §5.1 (`ezcbt_worker` hanya DML pada `jobs` dan `job_schedules`; semua DDL hanya lewat `ezcbt_migrator`), §10.4 (job membuat partisi 3 bulan ke depan), §12
- Pertanyaan: Dengan role apa `partition_maintenance` membuat partisi bulanan (DDL), dan dari mana daftar tabel induknya?
- Dampak bila salah: partisi bulan depan tidak terbentuk sehingga `INSERT` jawaban, log pelanggaran, dan audit gagal di awal bulan; atau role aplikasi mendapat hak DDL yang tidak perlu.
- Opsi yang terlihat: (a) fungsi `SECURITY DEFINER` milik `ezcbt_owner` dibuat lewat migrasi, `EXECUTE` hanya untuk `ezcbt_worker`; fungsi membuat partisi `<induk>_pYYYYMM` untuk setiap tabel `RANGE (created_at)` di skema `public` yang ditemukan dari katalog PostgreSQL, sehingga tabel berpartisi baru tidak perlu didaftarkan; (b) seperti (a), tetapi daftar tabel induk ditulis tetap di kode worker; (c) worker membuka koneksi `DATABASE_MIGRATOR_URL` khusus untuk job ini; (d) `ezcbt-migrator` membuat partisi 3 bulan ke depan setiap deploy, dan job hanya memeriksa serta memberi alert.
- Jawaban: (a). Fungsi `SECURITY DEFINER` milik `ezcbt_owner` dibuat lewat migrasi, `EXECUTE` hanya untuk `ezcbt_worker`; fungsi membuat partisi `<induk>_pYYYYMM` untuk setiap tabel `RANGE (created_at)` di skema `public` yang ditemukan dari katalog.

## Q-046 · ANSWERED · 2026-12-05
- Tugas: F0-20 (`partition_maintenance`), `retention_purge` (belum ada tugasnya)
- Dokumen: ARCHITECTURE-BACKEND.md §10.4 (`partition_maintenance` "menjalankan retensi"), §12 (job terpisah `retention_purge`); PRD 10.3 (retensi jawaban dan log pelanggaran 2 tahun ajaran, log login 1 tahun, "kecuali tenant memperpanjang")
- Pertanyaan: Apakah F0-20 ikut menjalankan retensi? Partisi bulanan berisi data semua tenant, sedangkan retensi PRD 10.3 berlaku per tenant dan dihitung dalam tahun ajaran, jadi partisi tidak bisa dihapus utuh bila ada tenant yang memperpanjang.
- Dampak bila salah: data siswa terhapus sebelum waktunya bagi tenant yang memperpanjang retensi, atau data tidak pernah terhapus (melanggar minimisasi UU PDP).
- Opsi yang terlihat: (a) F0-20 hanya membuat partisi; retensi dikerjakan `retention_purge` di tugas tersendiri yang menghapus per tenant; (b) `partition_maintenance` menghapus partisi utuh yang lebih tua dari retensi terpanjang di antara semua tenant, dan `retention_purge` menghapus baris per tenant sebelum itu.
- Jawaban: (a). F0-20 hanya membuat partisi; retensi dikerjakan `retention_purge` di tugas tersendiri yang menghapus per tenant.

## Q-047 · ANSWERED · 2026-12-05
- Tugas: F0-20 (`assignment_expiry`), F0-14
- Dokumen: TASKLIST.md F0-20 dan F0-14; ARCHITECTURE-BACKEND.md §5.1 (`ezcbt_app` hanya `SELECT` pada `tenants`), §9 (`user_role_assignments`, perubahan penugasan menaikkan `tenants.authz_epoch`), §12 (`assignment_expiry` tiap 5 menit)
- Pertanyaan: Bagaimana F0-20 membuat job `assignment_expiry`, padahal tabel `user_role_assignments` baru dibuat di F0-14 (WAITING) dan role `ezcbt_app` tidak boleh `UPDATE` `tenants.authz_epoch`?
- Dampak bila salah: penugasan pengawas yang sudah kedaluwarsa tetap berlaku sampai cache izin habis; atau tabel penugasan dibuat lebih dulu tanpa rancangan F0-14.
- Opsi yang terlihat: (a) `assignment_expiry` dipindah ke F0-14; F0-20 menyerahkan runner, penjadwal, dan `partition_maintenance`, dan TASKLIST diperbarui; (b) F0-20 membuat `user_role_assignments` lebih awal. Hak `UPDATE` atas `authz_epoch` tetap perlu diputuskan di F0-14 pada kedua opsi.
- Jawaban: (a). `assignment_expiry` dipindah ke F0-14; F0-20 menyerahkan runner, penjadwal, dan `partition_maintenance`. Hak `UPDATE` atas `authz_epoch` diputuskan di F0-14.

## Q-048 · ANSWERED · 2026-12-05
- Tugas: F0-20; memengaruhi semua job (BE §12)
- Dokumen: ARCHITECTURE-BACKEND.md §4 (tidak ada variabel worker selain `DATABASE_WORKER_QUEUE_URL`), §12 (kolom `status`, `attempts`, `max_attempts`, `locked_by`, `locked_until`; hanya nilai `queued` dan `failed` yang disebut; "retry backoff eksponensial" tanpa angka)
- Pertanyaan: Apa nilai `jobs.status` selain `queued` dan `failed`, bagaimana job yang lease-nya (`locked_until`) habis karena worker mati, dan berapa angka antreannya?
- Dampak bila salah: job yang workernya mati tidak pernah dijalankan ulang (misalnya auto-submit), atau job dijalankan dua kali karena lease terlalu pendek.
- Opsi yang terlihat: (a) status `queued | running | succeeded | failed`; job `running` dengan `locked_until < now()` dikembalikan ke `queued` oleh worker berikutnya (terhitung satu percobaan); angka sebagai konfigurasi dengan bawaan `WORKER_POLL_INTERVAL_MS=1000`, `WORKER_BATCH_SIZE=10`, `WORKER_LEASE_SECS=300`, `max_attempts` bawaan 5, backoff `min(30 detik × 2^(attempts−1), 1 jam)`; (b) angka lain dari pemilik produk.
- Jawaban: (a). Status `queued | running | succeeded | failed`; job `running` dengan `locked_until < now()` dikembalikan ke `queued` (terhitung satu percobaan); `WORKER_POLL_INTERVAL_MS=1000`, `WORKER_BATCH_SIZE=10`, `WORKER_LEASE_SECS=300`, `max_attempts` bawaan 5, backoff `min(30 detik × 2^(attempts−1), 1 jam)`.

## Q-049 · ANSWERED · 2026-12-05
- Tugas: F0-20; memengaruhi semua job berulang (BE §12)
- Dokumen: ARCHITECTURE-BACKEND.md §3 (tidak ada crate cron), §12 (`job_schedules(kind, tenant_id NULL, cron, next_run_at, enabled)`; jadwal "tiap menit", "tiap 10 detik", "harian", "harian 00:15 zona tenant")
- Pertanyaan: Format apa yang disimpan di `job_schedules.cron`, pada zona waktu apa dihitung, dan jam berapa `partition_maintenance` harian berjalan?
- Dampak bila salah: job harian berjalan di jam sibuk ujian; jadwal "tiap 10 detik" (`presence_status_sweep`) tidak bisa dinyatakan dengan cron 5 kolom.
- Opsi yang terlihat: (a) cron 5 kolom standar (`*`, daftar, rentang, langkah) dihitung dalam UTC, dengan parser kecil di crate `worker` tanpa dependensi baru; zona tenant ditambahkan bersama `tenant_usage_daily`; `presence_status_sweep` tidak memakai `job_schedules`; jadwal global dibuat lewat migrasi: `partition_maintenance` `0 18 * * *` UTC (01.00 WIB); (b) crate cron dari crates.io lewat ADR; (c) kolom `cron` berisi interval detik, bukan ekspresi cron.
- Jawaban: (a). Cron 5 kolom standar dihitung dalam UTC, parser di crate `worker` tanpa dependensi baru; `presence_status_sweep` tidak memakai `job_schedules`; jadwal global dibuat lewat migrasi, `partition_maintenance` `0 18 * * *` UTC.

## Q-050 · ANSWERED · 2026-12-08
- Tugas: F0-22; memengaruhi F0-12, F0-13, F0-14, F0-16, F0-18, dan tugas dekripsi Kartu Login
- Dokumen: TASKLIST.md F0-22 (penerimaan: "Semua aksi sensitif F0 (penugasan, kebijakan, impersonasi, dekripsi) tercatat dengan pelaku"); dependensi F0-22 hanya F0-10
- Pertanyaan: Aksi penugasan (F0-12/13), kebijakan (F0-14), impersonasi (F0-18), dan dekripsi (`RevealCardPasswords`) belum ada. Bagaimana kriteria penerimaan F0-22 dipenuhi?
- Dampak bila salah: F0-22 tidak pernah bisa `DONE`, atau aksi sensitif yang dibuat belakangan lupa ditulis ke audit.
- Opsi yang terlihat: (a) F0-22 menyediakan tabel, port `AuditLog`, adapter, dan pencatatan login (AUD-02 login staf, AUD-03); penerimaan F0-22 diubah menjadi "port `AuditLog` tersedia dan diuji; login staf tercatat di `audit_logs`, setiap login tercatat di `login_logs`"; kriteria "tercatat di `audit_logs` dengan pelaku (F0-22)" ditambahkan ke baris F0-12, F0-13, F0-14, F0-16, dan F0-18 (beserta `platform_audit_logs` untuk F0-18); (b) F0-22 `BLOCKED` sampai tugas-tugas itu selesai.
- Jawaban: (a). F0-22 menyediakan tabel, port `AuditLog`, adapter, dan pencatatan login; penerimaan F0-22 diubah; kriteria audit ditambahkan ke F0-12, F0-13, F0-14, F0-16, dan F0-18.

## Q-051 · ANSWERED · 2026-12-08
- Tugas: F0-22
- Dokumen: PRD 8 (hanya nama tabel `audit_logs`, `login_logs`, `platform_audit_logs`); PRD AUD-03 (waktu, perangkat, IP); BE §10.4 (partisi `RANGE (created_at)`, PK menyertakan `created_at`)
- Pertanyaan: Kolom ketiga tabel tidak tertulis. Bolehkah kolom usulan dikunci lewat persetujuan rencana F0-22, seperti Q-021 dan Q-028?
- Dampak bila salah: skema audit harus diubah setelah berisi data yang tidak boleh hilang.
- Opsi yang terlihat: (a) kolom usulan dikunci lewat persetujuan rencana F0-22; (b) F0-22 `BLOCKED` sampai kolom dirinci di BE.
- Jawaban: (a). Kolom usulan dikunci lewat persetujuan rencana F0-22.

## Q-052 · ANSWERED · 2026-12-08
- Tugas: F0-22; memengaruhi semua tugas yang menulis audit dan F3-09 (UI audit)
- Dokumen: PRD AUD-02 (kategori aksi), PRD 3.2 (kode izin `sumber:aksi`); tidak ada daftar kode aksi audit
- Pertanyaan: Kode apa yang disimpan di kolom aksi `audit_logs` dan `platform_audit_logs`?
- Dampak bila salah: kode aksi tidak konsisten antartugas sehingga filter dan rekap audit (F3-09, PRD 3.7) tidak dapat diandalkan.
- Opsi yang terlihat: (a) format `sumber:aksi` seperti katalog izin: aksi yang dijaga izin memakai kode izinnya (misalnya `credentials:decrypt`), aksi tanpa izin memakai kode baru yang disetujui di rencana tugasnya; F0-22 hanya menambah `auth:login`; daftar dikunci sebagai enum di crate `domain` dan diperluas tugas pemakai; (b) teks bebas tanpa daftar.
- Jawaban: (a). Format `sumber:aksi` seperti katalog izin; aksi berizin memakai kode izinnya; F0-22 hanya menambah `auth:login`; daftar berupa enum di crate `domain`.

## Q-053 · ANSWERED · 2026-12-08
- Tugas: F0-22; memengaruhi ABAC-09 (rentang IP sekolah) dan `RateLimiter`
- Dokumen: PRD AUD-03 (IP); BE §16 (API hanya di belakang reverse proxy, ADR-S06); BE §4 (tidak ada variabel proxy tepercaya)
- Pertanyaan: Dari mana IP klien diambil? Di belakang reverse proxy, alamat soket adalah alamat proxy.
- Dampak bila salah: semua riwayat login berisi IP proxy, atau IP dapat dipalsukan klien lewat header `X-Forwarded-For`.
- Opsi yang terlihat: (a) entri paling kanan `X-Forwarded-For` (ditambahkan reverse proxy; API tidak terbuka ke internet menurut BE §16), bila tidak ada pakai alamat soket; tanpa variabel lingkungan baru; (b) variabel lingkungan daftar proxy tepercaya (perubahan BE §4 lewat ADR); (c) IP tidak dicatat sampai S-06.
- Jawaban: (a). Entri paling kanan `X-Forwarded-For`, bila tidak ada alamat soket; tanpa variabel lingkungan baru.

## Q-054 · ANSWERED · 2026-12-08
- Tugas: F0-22
- Dokumen: BE §8.1 langkah 7 (`login_logs` dicatat setelah sesi dibuat); PRD AUD-03 (riwayat login per pengguna); AGENT.md §8 (password tidak boleh masuk log)
- Pertanyaan: Apakah login yang gagal juga dicatat di `login_logs`?
- Dampak bila salah: percobaan menebak password akun tertentu tidak terlihat di riwayat login, atau password yang salah diketik di kolom username tersimpan di log.
- Opsi yang terlihat: (a) dicatat berhasil dan gagal untuk akun yang ada, dengan hasil berupa `success` atau kode galat BE §7.2 yang dikembalikan; username yang tidak dikenal tidak dicatat (bisa berisi password salah ketik); siswa juga dicatat; (b) hanya login berhasil, sesuai letak langkah 7.
- Jawaban: (a). Login berhasil dan gagal dicatat untuk akun yang ada; username tidak dikenal tidak dicatat; siswa juga dicatat.

## Q-055 · ANSWERED · 2026-12-08
- Tugas: F0-12; memengaruhi API Kontrol Akses, peran kustom (P1), ETL v1.6 (PRD 3.9)
- Dokumen: BE §9.2 (`roles.is_locked` tanpa definisi); PRD 3.2 (peran kustom boleh mewarisi peran sistem tetapi tidak boleh memuat izin terkunci); PRD 3.3 (izin terkunci hanya untuk peran sistem yang ditentukan platform); PRD 3.9 (matriks hak akses yang diubah sekolah menjadi izin pada peran yang sesuai)
- Pertanyaan: Apakah tenant boleh mengubah izin peran sistem, dan apa arti `roles.is_locked`?
- Dampak bila salah: sinkronisasi katalog menimpa perubahan sekolah, atau peran kustom mendapat izin terkunci lewat pewarisan.
- Opsi yang terlihat: (a) izin bawaan peran sistem ditetapkan di `catalog.rs` dan di-seed per tenant; tenant boleh menambah atau mencabut izin normal dan sensitif pada peran sistem (PRD 3.9), tetapi tidak izin terkunci; seed dan sinkronisasi hanya menambah yang belum ada, tidak pernah mencabut; `is_locked = true` berarti peran itu (atau juniornya) memuat izin terkunci sehingga tidak dapat diwarisi peran kustom, yaitu `admin_sekolah` dan `operator`; (b) izin peran sistem tetap dan tidak dapat diubah tenant; kustomisasi hanya lewat peran kustom (P1); `is_locked` = peran sistem; (c) arti lain dari pemilik produk.
- Jawaban: (a). Izin bawaan peran sistem dari `catalog.rs`; tenant boleh menambah atau mencabut izin normal dan sensitif, tidak izin terkunci; seed dan sinkronisasi hanya menambah; `is_locked = true` untuk peran yang memuat izin terkunci (`admin_sekolah`, `operator`) sehingga tidak dapat diwarisi peran kustom.

## Q-056 · ANSWERED · 2026-12-08
- Tugas: F0-12; memengaruhi F0-14 (izin efektif dibaca dari `user_role_assignments`), pembuatan akun, ETL
- Dokumen: Q-028 (`users.role` dipertahankan di samping `user_role_assignments`); Q-037; BE §9.3
- Pertanyaan: Apakah pengguna yang sudah ada mendapat penugasan peran otomatis sesuai `users.role`?
- Dampak bila salah: setelah F0-14, staf yang sudah ada tidak punya izin apa pun, atau penugasan dobel saat ETL.
- Opsi yang terlihat: (a) seed peran sistem sekaligus membuat satu penugasan bercakupan `tenant`, tanpa masa berlaku, `granted_by` NULL (sistem), untuk setiap pengguna sesuai `users.role` yang belum punya penugasan peran itu; tugas yang membuat akun menulis keduanya; (b) tidak ada penugasan otomatis; penugasan hanya lewat API Kontrol Akses, provisioning (F0-18), dan ETL.
- Jawaban: (a). Seed peran sistem membuat penugasan bercakupan `tenant`, tanpa masa berlaku, `granted_by` NULL, sesuai `users.role`.

## Q-057 · ANSWERED · 2026-12-08
- Tugas: F0-12; memengaruhi F0-18 (provisioning), deploy staging
- Dokumen: BE §5.3 (policy `tenant_isolation` hanya `TO ezcbt_app`, `FORCE ROW LEVEL SECURITY`); bootstrap role (semua `NOBYPASSRLS`); BE §9.1 (migrator hanya menyinkronkan `permissions`); TASKLIST F0-12 ("seed peran sistem per tenant")
- Pertanyaan: Lewat apa peran sistem di-seed ke tenant yang sudah ada? `ezcbt_migrator` (berjalan sebagai `ezcbt_owner`) tidak dapat menulis tabel tenant karena `FORCE ROW LEVEL SECURITY`.
- Dampak bila salah: tenant dev dan staging tidak punya peran, atau policy RLS dilonggarkan tanpa ADR.
- Opsi yang terlihat: (a) seed dijalankan use case `SeedSystemRoles` lewat `ezcbt_app` dalam konteks tenant (idempoten), dipanggil provisioning F0-18; tenant yang sudah ada di-seed lewat subperintah baru `ezcbt-migrator seed-system-roles`, yang memakai `DATABASE_URL` (role `ezcbt_app`, BE §4) dan berjalan untuk semua tenant; `make dev-seed` memanggilnya; (b) policy RLS ditambah untuk `ezcbt_owner` agar migrator men-seed semua tenant setelah migrasi (perubahan BE §5.3 lewat ADR).
- Jawaban: (a). Use case `SeedSystemRoles` lewat `ezcbt_app`; tenant yang sudah ada di-seed lewat `ezcbt-migrator seed-system-roles` dengan `DATABASE_URL`; `make dev-seed` memanggilnya.

## Q-058 · ANSWERED · 2026-12-08
- Tugas: F0-12 (tidak memblokir); memengaruhi F0-13, F0-25
- Dokumen: PRD 9 (`/admin/access/roles`, `/admin/access/roles/:id/permissions`, `/admin/access/roles/:id/parents`, `/admin/access/assignments`, `/admin/access/constraints`, `/admin/access/policies`); TASKLIST F0-12 s.d. F0-17 (tidak ada yang menyebut rute ini); F0-25 (halaman *Kontrol Akses* bergantung pada F0-17 dan F0-18)
- Pertanyaan: Tugas mana yang membuat API Kontrol Akses (peran, izin peran, hierarki, penugasan, batasan, kebijakan)?
- Dampak bila salah: halaman *Kontrol Akses* F0-25 tidak punya API, atau API dibuat di tugas yang dependensinya belum siap.
- Opsi yang terlihat: (a) tugas baru F0-28 "API Kontrol Akses" dengan dependensi F0-13, F0-14, F0-15, F0-16, dan F0-25 bergantung padanya; F0-12 hanya menyediakan use case dan repository (termasuk tambah sisi hierarki yang menolak siklus) tanpa rute; (b) digabung ke F0-17.
- Jawaban: (a). Tugas baru F0-28 "API Kontrol Akses" dengan dependensi F0-13, F0-14, F0-15, F0-16; F0-25 bergantung padanya.

## Q-059 · ANSWERED · 2026-12-08
- Tugas: F0-13; memengaruhi F0-16, F0-18, F1-01, F1-05, F1-08, peran Auditor (P1)
- Dokumen: PRD 3.4 (tabel batasan); BE §9.4, §9.5; TASKLIST F0-13 ("Semua aturan tabel PRD 3.4 punya tes")
- Pertanyaan: Bagaimana aturan PRD 3.4 yang bergantung pada entitas yang belum ada ditangani di F0-13? Lima dari delapan aturan memerlukan tabel atau peran yang belum dibuat:
  - SSD pembuat paket soal ↔ Pengawas ujian itu membutuhkan paket soal (F1-05) dan ujian (F1-08).
  - Prasyarat ruang/sesi membutuhkan ujian, ruang, dan sesi (F1-01, F1-08).
  - SSD peran platform ↔ peran tenant dan DSD impersonasi membutuhkan `platform_users` dan `impersonation_sessions` (F0-18).
  - DSD Auditor membutuhkan peran Auditor (P1).
  - DSD dijalankan saat aktivasi peran, yang memakai `session_active_roles` (F0-16).
- Dampak bila salah: F0-13 tidak dapat memenuhi kriteria "semua aturan punya tes", atau aturan dibuat di atas tabel yang belum dirancang.
- Opsi yang terlihat: (a) F0-13 membuat `sod_constraints` dan `role_cardinality`, men-seed batasan sistem yang sudah dapat dinyatakan (SSD Siswa ↔ staf, minimal 1 Admin Sekolah aktif), membuat use case `AssignRole` dan `RevokeRole` yang menegakkan SSD, kardinalitas, dan prasyarat "akun staf aktif", serta fungsi domain pemeriksa DSD yang dipakai F0-16; aturan lainnya menjadi kriteria penerimaan tugas pembuat entitasnya (F1-08 untuk SSD paket ↔ Pengawas dan prasyarat ruang/sesi, F0-16 untuk penegakan DSD, F0-18 untuk SSD platform, DSD impersonasi, dan minimal 2 Super Admin Platform; Auditor bersama tugas P1-nya), dan TASKLIST diperbarui; (b) F0-13 ditunda sampai entitas tersebut ada.
- Jawaban: (a). F0-13 membuat `sod_constraints` dan `role_cardinality`, men-seed SSD Siswa ↔ staf dan minimal 1 Admin Sekolah aktif, membuat `AssignRole` dan `RevokeRole` (SSD, kardinalitas, prasyarat akun staf aktif) dan fungsi domain pemeriksa DSD; aturan lain menjadi kriteria F1-08, F0-16, F0-18, dan tugas Auditor (P1).

## Q-060 · ANSWERED · 2026-12-08
- Tugas: F0-13; memengaruhi F1-02 (import siswa), F1-03, ETL
- Dokumen: PRD 3.4 ("Siswa tidak dapat memegang peran staf apa pun"); BE §9.5 (`sod_constraints(kind, role_ids, max_count)`; SSD ditolak bila jumlah peran user dalam himpunan ≥ `max_count`)
- Pertanyaan: Bagaimana SSD "Siswa tidak dapat memegang peran staf apa pun" dinyatakan dengan `role_ids` dan `max_count`? Satu himpunan {siswa, semua peran staf} dengan `max_count = 1` juga melarang staf memegang dua peran staf (misalnya Guru + Proktor), sedangkan PRD hanya melarang Siswa + staf.
- Dampak bila salah: staf tidak dapat memegang lebih dari satu peran, atau siswa dapat diberi peran staf.
- Opsi yang terlihat: (a) satu baris SSD per peran staf, berisi himpunan {siswa, peran itu} dengan `max_count = 1` (enam baris sistem); peran kustom (P1) menambah barisnya saat dibuat. Peran dihitung per peran berbeda, bukan per penugasan, sehingga Guru dengan dua cakupan dihitung satu; (b) aturan Siswa ↔ staf ditegakkan di kode sebagai aturan tetap (peran `siswa` vs peran lain mana pun), dan `sod_constraints` hanya memuat batasan yang dapat diatur.
- Jawaban: (a). Satu baris SSD sistem per peran staf berisi {siswa, peran itu} dengan `max_count = 1`; peran kustom (P1) menambah barisnya; peran dihitung per peran berbeda.

## Q-061 · ANSWERED · 2026-12-08
- Tugas: F0-13; memengaruhi F0-16, F0-28, FE (pesan galat)
- Dokumen: PRD 3.4 ("ditolak dengan kode `constraint_violation` dan nama batasannya, misalnya 'Siswa tidak dapat memegang peran staf'"); BE §7.2; BE §9.2 (satu-satunya nama yang ditulis: `role_hierarchy_cycle`)
- Pertanyaan: Apa isi `details.constraint` untuk setiap batasan PRD 3.4?
- Dampak bila salah: frontend tidak dapat menampilkan pesan yang tepat, atau nama berubah di tengah jalan dan memutus klien.
- Opsi yang terlihat: (a) kode tetap per jenis aturan: `ssd_student_staff`, `ssd_package_author_proctor`, `dsd_auditor_admin`, `dsd_impersonation`, `ssd_platform_tenant`, `cardinality_min_active`, `cardinality_max_active`, `prerequisite_scope`, `prerequisite_active_staff`; untuk baris `sod_constraints` ditambah `details.constraint_id`; teks pesan ("Siswa tidak dapat memegang peran staf") ada di i18n frontend; (b) `details.constraint` = ID baris `sod_constraints`, dan nama tampilan disimpan di tabel itu.
- Jawaban: (a). Kode tetap per jenis aturan (`ssd_student_staff`, `ssd_package_author_proctor`, `dsd_auditor_admin`, `dsd_impersonation`, `ssd_platform_tenant`, `cardinality_min_active`, `cardinality_max_active`, `prerequisite_scope`, `prerequisite_active_staff`), ditambah `details.constraint_id` untuk baris `sod_constraints`; teks pesan di i18n frontend.

## Q-062 · ANSWERED · 2026-12-08
- Tugas: F0-13; memengaruhi F0-14 (job `assignment_expiry`), F1-03 (nonaktifkan staf)
- Dokumen: PRD 3.4 ("Minimal 1 Admin Sekolah aktif per tenant (aturan v1.2.1)", "Batas atas jumlah Admin dapat diatur"); BE §9.5 (`role_cardinality(tenant_id, role_id, min_active, max_active)`)
- Pertanyaan: Apa arti "aktif" dalam kardinalitas, dan berapa batas atas bawaan jumlah Admin Sekolah?
- Dampak bila salah: penugasan yang kedaluwarsa atau akun yang dinonaktifkan membuat tenant tanpa Admin Sekolah, atau penugasan ditolak karena batas atas yang dikarang.
- Opsi yang terlihat: (a) yang dihitung adalah pengguna berbeda berstatus `active` yang punya penugasan peran itu bercakupan `tenant` dan berlaku sekarang; untuk `min_active` hanya penugasan tanpa `valid_until` yang dihitung, sehingga kedaluwarsa tidak dapat menurunkan jumlah di bawah minimum; `max_active` nullable dengan bawaan NULL (tanpa batas atas) sampai tenant mengaturnya; menonaktifkan akun dicek oleh tugas pengelolaan pengguna (F1-03); (b) arti atau angka lain dari pemilik produk.
- Jawaban: (a). Dihitung pengguna berbeda berstatus `active` dengan penugasan bercakupan `tenant` yang berlaku sekarang; `min_active` hanya menghitung penugasan tanpa `valid_until`; `max_active` nullable, bawaan NULL; penonaktifan akun dicek F1-03.

## Q-063 · ANSWERED · 2026-12-08
- Tugas: F0-14; memengaruhi F0-28 (`GET /admin/access/divergences`) dan tinjauan akses (PRD 3.7)
- Dokumen: PRD 3.6 (isi `authz_decision_logs`: pelaku, peran aktif, aksi, sumber daya, keputusan, kebijakan penentu, mode), PRD 3.8 (divergensi `shadow`), BE §9.6 langkah 5–6, BE §10.4 (partisi bulanan, primary key menyertakan `created_at`). Kolom kedua tabel tidak ditulis; isi `authz_divergences` tidak disebut.
- Pertanyaan: Kolom apa yang dipakai `authz_decision_logs` dan `authz_divergences`?
- Dampak bila salah: log tidak dapat menjawab "siapa memakai izin sensitif" (PRD 3.7), atau divergensi tidak dapat ditinjau sebelum kebijakan dinaikkan ke `enforce`.
- Opsi yang terlihat: (a) keduanya dipartisi `RANGE (created_at)` per bulan dengan primary key `(tenant_id, created_at, id)`, RLS `tenant_isolation`, `ezcbt_app` hanya `SELECT, INSERT`. `authz_decision_logs(tenant_id, id, created_at, user_id, session_id, active_role_ids uuid[], action text, resource_type text, resource_id text NULL, decision text CHECK ('allow','deny'), rbac_granted bool, policy_ids text[], mode text CHECK ('enforce','shadow'))`, dengan `policy_ids` = `@id` kebijakan penentu dan `mode` = mode PolicySet yang menghasilkan keputusan itu. `authz_divergences(tenant_id, id, created_at, user_id, session_id, action, resource_type, resource_id NULL, enforce_decision text, shadow_decision text, policy_ids text[])`, dengan `policy_ids` = `@id` penentu keputusan shadow; (b) kolom lain dari pemilik produk.
- Jawaban: (a). Kedua tabel dipartisi bulanan dengan primary key `(tenant_id, created_at, id)`, RLS `tenant_isolation`, `ezcbt_app` hanya `SELECT, INSERT`; kolom seperti opsi (a).

## Q-064 · ANSWERED · 2026-12-08
- Tugas: F0-14; memengaruhi F0-12 dan F0-13 (sudah DONE), F0-16, F0-28
- Dokumen: BE §5.1 (`ezcbt_app` hanya `SELECT` pada `tenants`), BE §9.8 (setiap perubahan peran, hierarki, izin peran, penugasan, batasan, kebijakan, atau `proctor_scope` menaikkan `tenants.authz_epoch` dalam transaksi yang sama), Q-047 (hak `UPDATE` atas `authz_epoch` diputuskan di F0-14). Use case F0-12 dan F0-13 belum menaikkan epoch.
- Pertanyaan: Bagaimana `ezcbt_app` menaikkan `authz_epoch`, dan apakah F0-14 menambahkannya ke use case F0-12/F0-13 yang sudah ada?
- Dampak bila salah: izin yang sudah dicabut tetap berlaku sampai cache habis (15 menit), atau `ezcbt_app` dapat mengubah kolom lain di `tenants` atau epoch tenant lain (tabel `tenants` tanpa RLS).
- Opsi yang terlihat: (a) fungsi `bump_authz_epoch()` `SECURITY DEFINER` milik pemilik migrasi, yang hanya menaikkan epoch tenant dari `app.tenant_id` transaksi berjalan; `EXECUTE` hanya untuk `ezcbt_app`. F0-14 memanggilnya dari semua mutasi yang sudah ada (seed peran sistem, `AddRoleParent`, `AssignRole`, `RevokeRole`, `SetRoleMaxActive`), dari perubahan mode kebijakan, dan dari job `assignment_expiry`; `proctor_scope` dipasang oleh tugas yang mengubah setelan tenant; (b) `GRANT UPDATE (authz_epoch) ON tenants TO ezcbt_app`, ditambah RLS pada `tenants` untuk `UPDATE`; (c) cara lain dari pemilik produk.
- Jawaban: (a). Fungsi `bump_authz_epoch()` `SECURITY DEFINER` yang hanya menaikkan epoch tenant transaksi berjalan, `EXECUTE` hanya untuk `ezcbt_app`; F0-14 memanggilnya dari seed peran sistem, `AddRoleParent`, `AssignRole`, `RevokeRole`, `SetRoleMaxActive`, perubahan mode kebijakan, dan `assignment_expiry`.

## Q-065 · ANSWERED · 2026-12-08
- Tugas: F0-14; memengaruhi F1-05, F1-08, F2-xx (pemuat atribut sumber daya)
- Dokumen: BE §9.1 (`PermissionDef { key, sensitivity, scopes }`), BE §9.6 (skema ringkas: entitas `Exam`, `Participant`, `QuestionPackage`, `User`; "satu action per kunci izin di `catalog.rs`, dihasilkan oleh xtask"; grup `exam_runtime_writes` dan `proctoring_actions`), PRD 3.5 ABAC-02 dan ABAC-05. Skema Cedar membutuhkan tipe resource (`appliesTo`) untuk setiap action, tetapi BE tidak menetapkannya untuk 42 kunci katalog; banyak kunci (`master:manage`, `settings:*`, `users:*`) tidak punya entitas resource; anggota `proctoring_actions` dan grup tulis konten untuk ABAC-02 tidak ditulis.
- Pertanyaan: Bagaimana tipe resource dan grup setiap action Cedar ditentukan?
- Dampak bila salah: kebijakan menolak atau mengizinkan action yang salah, atau skema tidak lolos validasi `Strict`.
- Opsi yang terlihat: (a) `PermissionDef` ditambah `resource` (salah satu entitas `Tenant`, `Exam`, `Participant`, `QuestionPackage`, `User`) dan `xtask` menghasilkan skema dari katalog. Entitas `Tenant` ditambahkan untuk izin tanpa sumber daya tertentu. Grup: `exam_runtime_writes` = `answers:save`, `exams:submit`; `proctoring_actions` = semua izin bercakupan pengawasan (12 kunci, `exams:monitor` sampai `participants:force_submit`); `owned_content_writes` (ABAC-02) = `questions:update`, `questions:delete`, `exams:update`, `exams:delete`, `results:grade`, `results:recalculate`. Atribut `Exam` dan `QuestionPackage` diisi oleh tugas yang membuat tabelnya; F0-14 menguji kebijakan dengan entitas sintetis; (b) pemetaan lain dari pemilik produk.
- Jawaban: (a). `PermissionDef` ditambah `resource` (`Tenant`, `Exam`, `Participant`, `QuestionPackage`, `User`); skema dihasilkan `xtask` dari katalog; grup `exam_runtime_writes`, `proctoring_actions` (12 kunci), dan `owned_content_writes` seperti opsi (a); atribut `Exam` dan `QuestionPackage` diisi tugas pembuat tabelnya.

## Q-066 · ANSWERED · 2026-12-08
- Tugas: F0-14
- Dokumen: PRD 3.5 ABAC-03 ("semua penulisan ditolak, kecuali simpan jawaban dan submit ujian yang sedang berjalan") bertentangan dengan teks ABAC-03 di BE §9.6 (`forbid` semua action, termasuk baca, `unless` `exam_runtime_writes`); BE §5.2 langkah 7 (`suspended` diteruskan, ABAC-03 yang membatasi); BE §7.2 dan PRD 9 (`tenant_suspended` 403).
- Pertanyaan: Apakah ABAC-03 juga menolak aksi baca, dan kode galat apa yang dikirim saat ABAC-03 menolak?
- Dampak bila salah: sekolah yang ditangguhkan tidak dapat melihat atau mengekspor datanya sendiri, atau justru masih dapat mengubah data.
- Opsi yang terlihat: (a) ikut PRD: ABAC-03 hanya menolak izin tulis (semua kunci kecuali `*:view`, `exams:monitor`, `access:review`; `exams:take` dihitung tulis), lewat grup `tenant_writes` yang dihasilkan dari katalog; penolakan oleh ABAC-03 dijawab `tenant_suspended`, penolakan lain `forbidden`; (b) ikut BE: semua action ditolak kecuali `exam_runtime_writes`, dijawab `tenant_suspended`.
- Jawaban: (a). ABAC-03 hanya menolak izin tulis (grup `tenant_writes` dari katalog; baca = `*:view`, `exams:monitor`, `access:review`); penolakan ABAC-03 dijawab `tenant_suspended`.

## Q-067 · ANSWERED · 2026-12-08
- Tugas: F0-14; memengaruhi F0-12 (katalog)
- Dokumen: BE §9.6 ABAC-04 (`Action::"data:delete"`), PRD 3.5 ABAC-04 ("hapus data"), `crates/domain/src/authz/catalog.rs` (F0-12, Q-006: tidak ada izin di luar tabel itu). Katalog tidak memuat `data:delete`; validasi `Strict` menolak action yang tidak ada di skema.
- Pertanyaan: Izin apa yang dimaksud "hapus data" di ABAC-04?
- Dampak bila salah: saat impersonasi, staf platform dapat menghapus data sekolah.
- Opsi yang terlihat: (a) `data:delete` diganti grup `data_deletes` berisi izin hapus di katalog (`questions:delete`, `exams:delete`); izin hapus yang ditambah kemudian masuk grup itu; (b) izin `data:delete` ditambahkan ke katalog.
- Jawaban: (a). `data:delete` diganti grup `data_deletes` (`questions:delete`, `exams:delete`).

## Q-068 · ANSWERED · 2026-12-08
- Tugas: F0-14; memengaruhi FE §9 (muat ulang menu), tugas WebSocket
- Dokumen: BE §9.8 dan FE §10 memakai event `authz_changed`; PRD 7.3 (katalog event) tidak memuatnya; AGENT.md: event harus ada di PRD 7.3.
- Pertanyaan: Apakah F0-14 mem-publish `authz_changed`, dan dengan isi apa?
- Dampak bila salah: menu dan izin di frontend tetap lama sampai halaman dimuat ulang, atau event dikirim tanpa kontrak.
- Opsi yang terlihat: (a) F0-14 mem-publish `authz_changed` dengan data `{}` ke `t:{tid}:staff` dan `t:{tid}:internal` setelah commit; PRD 7.3 diperbarui pemilik produk; evaluasi ulang langganan WebSocket dikerjakan tugas WebSocket. Cache izin selalu dibandingkan dengan `authz_epoch` dari PostgreSQL, sehingga kebenaran tidak bergantung pada event; (b) F0-14 tidak mem-publish; hanya perbandingan epoch; event ditambahkan setelah PRD 7.3 diperbarui.
- Jawaban: (a). F0-14 mem-publish `authz_changed` dengan data `{}` ke `t:{tid}:staff` dan `t:{tid}:internal` setelah commit; PRD 7.3 diperbarui pemilik produk; evaluasi ulang langganan WebSocket di tugas WebSocket.

## Q-069 · ANSWERED · 2026-12-08
- Tugas: F0-14; memengaruhi F0-28, F2-xx (ABAC-05 s.d. 07)
- Dokumen: TASKLIST F0-14 ("perubahan kebijakan dan modenya tercatat di `audit_logs` dengan pelaku", Q-050), BE §9.7 (`authz_policies`, `policies/defaults.toml`, mode ABAC-01 s.d. 04 terkunci `enforce`), PRD 3.8 (ABAC-05 s.d. 07 di Tahap B, F2). Kebijakan F0-14 (BASE, ABAC-01 s.d. 04) semuanya terkunci, jadi tidak ada mode yang dapat diubah; kode galat untuk mengubah kebijakan terkunci tidak ada di BE §7.2.
- Pertanyaan: Apa yang dibuat F0-14 untuk perubahan mode kebijakan?
- Dampak bila salah: use case dibuat tanpa kebijakan yang dapat diuji, atau kriteria audit tidak terpenuhi.
- Opsi yang terlihat: (a) F0-14 membuat tabel `authz_policies`, `policies/defaults.toml`, penyusunan PolicySet per mode (diuji dengan kebijakan `shadow` uji), dan use case `SetPolicyMode` tanpa rute: menolak kebijakan terkunci dengan `forbidden`, kebijakan tak dikenal dengan `not_found`, dan mencatat setiap perubahan di `audit_logs`; (b) F0-14 membuat tabel, `defaults.toml`, dan penyusunan PolicySet per mode; `SetPolicyMode` dan audit perubahan mode dipindah ke tugas yang pertama kali membuat kebijakan dapat diubah (ABAC-05 s.d. 07, F2) bersama rute F0-28; TASKLIST diperbarui.
- Jawaban: (a). F0-14 membuat `authz_policies`, `policies/defaults.toml`, penyusunan PolicySet per mode, dan use case `SetPolicyMode` tanpa rute (terkunci → `forbidden`, tak dikenal → `not_found`, setiap perubahan diaudit).

## Q-070 · ANSWERED · 2026-12-08
- Tugas: F0-14
- Dokumen: Q-008 (daftar lisensi `cargo deny`: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, CC0-1.0; lisensi lain butuh keputusan pemilik produk); ADR-0009 (`cedar-policy` 4.15)
- Pertanyaan: `cedar-policy-core` 4.15 membawa `ar_archive_writer` 0.5.5 berlisensi `Apache-2.0 WITH LLVM-exception` (dependensi build: `cedar-policy-core` → `stacker` → `psm` → `ar_archive_writer`), sehingga `cargo deny check licenses` gagal. Apakah lisensi ini diizinkan?
- Dampak bila salah: CI F0-14 gagal dan Cedar (ADR-0009) tidak dapat dipakai; atau lisensi di luar Q-008 masuk tanpa keputusan. LLVM-exception hanya menambah izin di atas Apache-2.0 (pengecualian atribusi untuk kode yang tertanam di biner hasil kompilasi).
- Opsi yang terlihat: (a) izinkan hanya untuk `ar_archive_writer` lewat `[[licenses.exceptions]]` di `deny.toml`, daftar `allow` Q-008 tetap; (b) tambahkan `Apache-2.0 WITH LLVM-exception` ke daftar `allow` untuk semua crate; (c) tidak diizinkan; Cedar diganti lewat ADR baru.
- Jawaban: (a). `Apache-2.0 WITH LLVM-exception` diizinkan hanya untuk `ar_archive_writer` lewat `[[licenses.exceptions]]`; daftar `allow` Q-008 tetap.

## Q-071 · ANSWERED · 2026-12-08
- Tugas: F0-16; memengaruhi FE §9 (pengalih *Bertindak sebagai*)
- Dokumen: PRD 9 (`GET /auth/session/roles`, `PUT /auth/session/roles`, "aktivasi peran, dicek DSD"); BE §9.4; tidak ada bentuk request/respons; kode field galat yang ada hanya `required`.
- Pertanyaan: Apa bentuk request dan respons kedua endpoint, dan galat apa untuk masukan yang tidak sah?
- Dampak bila salah: kontrak API dan frontend berbeda; galat tidak dapat dipetakan ke form.
- Opsi yang terlihat: (a) `GET` → `{ "roles": [{ "id", "key", "name", "active": bool }], "role_switch_required": bool }` berisi peran yang ditugaskan dan sedang berlaku; `PUT` body `{ "role_ids": [uuid] }` → 200 dengan bentuk yang sama dengan `GET`. Daftar kosong → `validation_failed` (`role_ids`: `required`); peran yang tidak ditugaskan atau tidak sedang berlaku → `validation_failed` (`role_ids`: kode field baru `invalid`); melanggar DSD → `constraint_violation`; (b) bentuk lain.
- Jawaban: (a). `GET` → `{ "roles": [{ "id", "key", "name", "active" }], "role_switch_required" }`; `PUT` body `{ "role_ids": [uuid] }` → 200 berbentuk sama; kosong → `required`; tidak ditugaskan/tidak berlaku → kode field baru `invalid`; DSD → `constraint_violation`.

## Q-072 · ANSWERED · 2026-12-08
- Tugas: F0-16
- Dokumen: BE §9.4 ("aktivasi mengikuti urutan prioritas peran (tertinggi dulu)"); urutan prioritas tidak didefinisikan di dokumen mana pun.
- Pertanyaan: Bagaimana urutan prioritas peran saat login bila peran yang ditugaskan melanggar DSD?
- Dampak bila salah: user login dengan peran aktif yang tidak diharapkan.
- Opsi yang terlihat: (a) peran dengan junior terbanyak di `role_closure` lebih dulu (Admin Sekolah, Operator, Koordinator/Proktor, Guru/Pengawas, Siswa), seri diurutkan `key`; peran ditambahkan satu per satu dan dilewati bila melanggar DSD dengan yang sudah aktif; (b) urutan tetap peran sistem di katalog; peran kustom (P1) di belakangnya.
- Jawaban: (a). Junior terbanyak di `role_closure` lebih dulu, seri menurut `key`; peran yang melanggar DSD dengan yang sudah aktif dilewati.

## Q-073 · ANSWERED · 2026-12-08
- Tugas: F0-16; memengaruhi F0-19 (`ConnCtx.authz_epoch`)
- Dokumen: BE §9.4 ("`authz_epoch` sesi dinaikkan"), BE §9.8 dan F0-14: `authz_epoch` ada di `tenants`, cache izin per sesi `t:{tid}:authz:{sid}` dibandingkan dengan epoch tenant. Tidak ada epoch per sesi.
- Pertanyaan: Bagaimana perubahan peran aktif satu sesi membatalkan cache izin sesi itu?
- Dampak bila salah: izin peran yang sudah dinonaktifkan tetap dipakai sampai TTL cache (15 menit), atau semua sesi tenant kehilangan cache untuk perubahan satu sesi.
- Opsi yang terlihat: (a) kolom baru `sessions.authz_epoch bigint DEFAULT 0`, dinaikkan di transaksi `PUT`; entri cache menyimpan epoch tenant dan epoch sesi, dan dipakai hanya bila keduanya sama dengan PostgreSQL (dibaca di transaksi keputusan yang sama); (b) tanpa kolom: kunci cache sesi dihapus setelah commit (bila Dragonfly gagal, izin lama bertahan sampai TTL); (c) menaikkan epoch tenant (semua sesi tenant menghitung ulang izin).
- Jawaban: (a). Kolom `sessions.authz_epoch`, dinaikkan oleh `PUT`; cache dipakai hanya bila epoch tenant dan epoch sesi sama dengan PostgreSQL.

## Q-074 · ANSWERED · 2026-12-08
- Tugas: F0-16
- Dokumen: PRD 3.3 ("Saat login, semua peran yang tidak bentrok DSD langsung aktif"); BE §9.4. Tidak diatur untuk peran yang ditugaskan, atau penugasan yang mulai berlaku, saat sesi sudah berjalan.
- Pertanyaan: Apakah peran yang ditugaskan atau mulai berlaku setelah login langsung aktif di sesi yang sedang berjalan?
- Dampak bila salah: misalnya Guru yang ditugaskan Pengawas pada hari ujian harus login ulang, atau peran baru aktif melanggar pilihan user.
- Opsi yang terlihat: (a) ya, bila tidak melanggar DSD dengan peran yang aktif; `session_active_roles` menyimpan peran yang dinonaktifkan user lewat `PUT` sebagai pengecualian (kolom `active bool`), sehingga peran baru aktif kecuali bentrok; (b) tidak, peran baru tidak aktif sampai user memilihnya lewat `PUT` atau login ulang; `GET` menampilkannya dengan `active: false`.
- Jawaban: (a). Peran baru langsung aktif bila tidak melanggar DSD; `session_active_roles` menyimpan pilihan user dengan kolom `active`.

## Q-075 · ANSWERED · 2026-12-08
- Tugas: F0-16
- Dokumen: BE §7.2 (`constraint_violation`, `details.constraint`); Q-061 (`dsd_auditor_admin`, `dsd_impersonation`, masing-masing untuk satu aturan sistem); `sod_constraints` tidak menyimpan kode batasan. Di F0-16 belum ada aturan DSD yang di-seed (Auditor P1, impersonasi F0-18).
- Pertanyaan: Nilai `details.constraint` apa untuk pelanggaran DSD saat `PUT /auth/session/roles`?
- Dampak bila salah: frontend tidak dapat menampilkan pesan yang tepat.
- Opsi yang terlihat: (a) F0-16 memakai kode baru `dsd` (umum) ditambah `details.constraint_id`; kode khusus `dsd_auditor_admin` dan `dsd_impersonation` dipakai tugas yang men-seed aturannya (Auditor, F0-18) lewat kolom kode di `sod_constraints`; (b) F0-16 menambah kolom `code` di `sod_constraints` sekarang dan pelanggaran memakai kode baris itu.
- Jawaban: (a). Kode baru `dsd` ditambah `details.constraint_id`; kode khusus menyusul bersama aturan yang di-seed.

## Q-076 · ANSWERED · 2026-12-08
- Tugas: F0-16; memengaruhi FE §9
- Dokumen: PRD 9 (`GET /auth/me`), FE §9 ("`GET /api/v1/auth/me` mengembalikan profil, peran aktif, dan izin efektif"); endpoint ini belum ada dan tidak ada tugas TASKLIST yang menyebutnya.
- Pertanyaan: Tugas mana yang membuat `GET /auth/me`?
- Dampak bila salah: frontend tidak punya sumber peran aktif dan izin efektif.
- Opsi yang terlihat: (a) F0-16, karena peran aktif dan izin efektif (F0-14 `effective_permissions`) baru tersedia sekarang; TASKLIST diperbarui; (b) tugas terpisah baru setelah F0-15 (rute ber-`.perm()`/login).
- Jawaban: (a). `GET /auth/me` dibuat di F0-16; TASKLIST diperbarui.

## Q-077 · ANSWERED · 2026-12-08
- Tugas: F0-16; memengaruhi FE §9
- Dokumen: FE §9 ("`GET /api/v1/auth/me` mengembalikan profil, peran aktif, dan izin efektif (kunci + cakupan ringkas)"); PRD 9; Q-076. Bentuk respons tidak didefinisikan.
- Pertanyaan: Apa bentuk respons `GET /auth/me`?
- Dampak bila salah: frontend dan backend berbeda kontrak untuk menu dan pemeriksaan izin di UI.
- Opsi yang terlihat: (a) `{ "user": { "id", "username", "role" }, "roles": [bentuk sama dengan GET /auth/session/roles], "role_switch_required", "permissions": [{ "key", "scopes": [{ "type", "exam_id"?, "session_slot_id"?, "room_id"?, "class_id"?, "subject_id"? }] }] }`, hanya izin dari peran aktif, digabung per kunci; (b) bentuk lain.
- Jawaban: (a).

## Q-078 · ANSWERED · 2026-12-16
- Tugas: F0-15
- Dokumen: BE §9.9 dan AGENT.md MUST ("setiap rute ... `.perm(perm::…)` atau ditandai eksplisit `.public()`"); Q-071 dan Q-076 (`GET`/`PUT /auth/session/roles` dan `GET /auth/me` "hanya butuh login, tanpa izin"); `POST /auth/logout` juga butuh access token tanpa izin. Registri hanya mengenal dua jenis deklarasi.
- Pertanyaan: Bagaimana rute yang butuh login tetapi tanpa izin dideklarasikan di registri?
- Dampak bila salah: rute berisi data pengguna salah ditandai publik sehingga `check-routes` tidak bisa membedakannya dari rute tanpa login, atau dibuat izin baru yang tidak ada di katalog PRD 3.2.
- Opsi yang terlihat: (a) deklarasi ketiga `.authenticated()`: wajib access token sah, tanpa izin; `check-routes` menerima `perm`, `public`, atau `authenticated`; tes `tests/authz` untuk rute ini: tanpa token 401, dengan token sah 2xx; (b) ditandai `.public()` dan login tetap dijaga extractor `Principal` di handler; (c) izin katalog baru untuk rute ini (butuh perubahan PRD 3.2).
- Jawaban: (a). Deklarasi ketiga `.authenticated()`: wajib access token sah, tanpa izin; `check-routes` menerima `perm`, `public`, atau `authenticated`; tes `tests/authz` untuk rute ini: tanpa token 401, dengan token sah 2xx.

## Q-079 · ANSWERED · 2026-12-16
- Tugas: F0-15
- Dokumen: BE §9.9 ("`perm(...)` menambahkan extractor yang menjalankan pemeriksaan RBAC kasar (`rbac_granted` tanpa atribut sumber daya)"); BE §9.6 butir 6 (`authz_decision_logs` untuk setiap `deny`); BE §7.2 (`forbidden`, detail izin bila aman). Tidak dijelaskan apakah pemeriksaan kasar lewat Cedar, cakupan mana yang dihitung, dan apakah penolakannya dicatat.
- Pertanyaan: Apa persisnya pemeriksaan `.perm(x)` di tingkat rute?
- Dampak bila salah: pengawas bercakupan ujian ditolak di rute sebelum use case sempat memeriksa ujiannya, atau penolakan di tingkat rute tidak tercatat di `authz_decision_logs` sehingga percobaan akses tidak terlihat auditor.
- Opsi yang terlihat: (a) RBAC murni dari izin efektif sesi (cache F0-14): lolos bila peran aktif punya grant `x` pada cakupan apa pun; tanpa Cedar; gagal → 403 `forbidden` dengan `details.permission = x` dan satu baris `authz_decision_logs` (`decision = deny`, `rbac_granted = false`, `policy_ids` kosong, `resource_type = tenant`); pemeriksaan atribut dan kebijakan ABAC tetap di use case lewat `Authorizer`; (b) sama dengan (a) tetapi penolakan tingkat rute tidak dicatat; (c) memanggil `Authorizer::authorize` dengan sumber daya tenant (Cedar penuh); grant bercakupan ujian/kelas/mapel tidak lolos di rute.
- Jawaban: (a). RBAC murni dari izin efektif sesi (cache F0-14): lolos bila peran aktif punya grant `x` pada cakupan apa pun; tanpa Cedar; gagal → 403 `forbidden` dengan `details.permission = x` dan satu baris `authz_decision_logs` (`decision = deny`, `rbac_granted = false`, `policy_ids` kosong, `resource_type = tenant`); pemeriksaan atribut dan kebijakan ABAC tetap di use case lewat `Authorizer`.

## Q-080 · ANSWERED · 2026-12-15
- Tugas: F0-17
- Dokumen: PRD 3.7 ("Izin → peran yang memberinya (langsung atau warisan) → user dan cakupan penugasannya → kebijakan yang membatasi"); PRD 9 (`GET /admin/access/review/permissions/:key`, paginasi cursor); BE §9.10. Bentuk respons tidak didefinisikan.
- Pertanyaan: Apa bentuk respons `GET /admin/access/review/permissions/:key` ("siapa bisa X")?
- Dampak bila salah: frontend tab *Tinjauan Akses* dan backend berbeda kontrak; izin yang dimiliki semua siswa (misalnya `exams:take`) menghasilkan ribuan baris tanpa paginasi.
- Opsi yang terlihat: (a) `{ "permission": { "key", "sensitivity" }, "items": [{ "user": { "id", "username", "role" }, "assigned_role": { "id", "key", "name" }, "source_role": { "id", "key", "name" }, "path": [key peran dari assigned_role turun ke source_role], "scope": { bentuk cakupan Q-077 }, "valid_from", "valid_until" }], "next_cursor": string | null, "policies": [{ "id", "mode" }] }`; satu baris per penugasan yang sedang berlaku dan memberi X; urut `username` lalu key peran; `?cursor=&limit=` dengan bawaan 50 dan maksimum 200; `policies` = kebijakan `forbid` yang scope action-nya mencakup X beserta mode di tenant itu; key di luar katalog → 404 `not_found`; (b) bentuk lain.
- Jawaban: (a).

## Q-081 · ANSWERED · 2026-12-15
- Tugas: F0-17
- Dokumen: PRD 3.7 ("Izin efektif Y, dikelompokkan per peran, dengan asal (peran langsung, warisan dari peran mana, cakupan, masa berlaku)"); PRD 9 (`GET /admin/access/review/users/:id`); BE §9.10. Bentuk respons tidak didefinisikan.
- Pertanyaan: Apa bentuk respons `GET /admin/access/review/users/:id` ("Y bisa apa")?
- Dampak bila salah: frontend dan backend berbeda kontrak; tidak jelas apakah yang ditampilkan peran yang ditugaskan atau hanya peran aktif sesi tertentu.
- Opsi yang terlihat: (a) `{ "user": { "id", "username", "role", "status" }, "assignments": [{ "id", "role": { "id", "key", "name" }, "scope", "valid_from", "valid_until", "permissions": [{ "key", "source_role": { "id", "key", "name" }, "path": [key peran] }] }] }`; dikelompokkan per penugasan yang sedang berlaku, mencakup semua peran yang ditugaskan (bukan peran aktif sesi), tanpa paginasi; pengguna tidak ada → 404 `not_found`; (b) bentuk lain.
- Jawaban: (a).

## Q-082 · ANSWERED · 2026-12-15
- Tugas: F0-17
- Dokumen: PRD 3.7 ("Bisakah Y melakukan X pada Z sekarang? ... diizinkan/ditolak, kebijakan penentu, dan alasannya"); PRD 9 (`POST /admin/access/simulate`); BE §9.10 (`Principal` sintetis, tanpa decision log). Bentuk body/respons dan cara menyebut Z tidak didefinisikan; tabel ujian, peserta, dan paket soal belum ada (F1-05, F1-08).
- Pertanyaan: Apa bentuk `POST /admin/access/simulate`, dan sumber daya Z apa yang didukung di F0-17?
- Dampak bila salah: simulasi memberi jawaban yang berbeda dari keputusan sebenarnya, atau frontend dan backend berbeda kontrak.
- Opsi yang terlihat: (a) body `{ "user_id", "permission", "resource": { "type": "tenant" } | { "type": "user", "id" } }`; tipe `exam`, `participant`, dan `question_package` ditambahkan tugas yang membuat tabelnya, sampai itu → 422 `validation_failed` (`resource`: `invalid`); principal sintetis = sesi baru tanpa pilihan peran (peran aktif sama dengan saat login, Q-072), `impersonating` false, `client_ip` dari permintaan; hanya PolicySet enforce yang dievaluasi; respons `{ "decision": "allow" | "deny", "rbac_granted", "policy_ids": [ID kebijakan penentu], "reason": "allowed" | "no_grant" | "policy_forbid" }`; tidak menulis `authz_decision_logs`; (b) bentuk lain.
- Jawaban: (a).

## Q-083 · ANSWERED · 2026-12-15
- Tugas: F0-17
- Dokumen: PRD 9 (`GET /admin/access/divergences`, paginasi cursor); BE §9.6 butir 5, §9.7; tabel `authz_divergences` (migrasi 0008). Filter dan bentuk respons tidak didefinisikan.
- Pertanyaan: Apa filter dan bentuk respons `GET /admin/access/divergences`?
- Dampak bila salah: admin tidak dapat menilai kebijakan shadow sebelum dipindah ke enforce.
- Opsi yang terlihat: (a) `?from=&to=&policy_id=&cursor=&limit=` (semua opsional; bawaan 50, maksimum 200), urut terbaru dulu; `{ "items": [{ "id", "created_at", "user": { "id", "username" }, "action", "resource_type", "resource_id", "enforce_decision", "shadow_decision", "policy_ids" }], "next_cursor": string | null }`; (b) bentuk lain.
- Jawaban: (a).

## Q-084 · ANSWERED · 2026-12-15
- Tugas: F0-19
- Dokumen: BE §11.3 (`exam:{eid}:staff` lewat frame `subscribe`, syarat `Authorizer` `exams:monitor` pada ujian itu termasuk ABAC-05/06; `exam:{eid}:students` otomatis saat peserta memulai ujian); TASKLIST F1-08 (manajemen ujian, peserta) dan F2-01 (katalog event). Tabel ujian dan peserta belum ada di F0-19.
- Pertanyaan: Bagaimana F0-19 menangani kanal ujian sebelum tabel ujian dan peserta ada?
- Dampak bila salah: pengawas menerima event ujian yang tidak berhak diawasinya, atau gateway dibangun dengan pemeriksaan sementara yang lupa diganti.
- Opsi yang terlihat: (a) F0-19 membangun frame `subscribe`/`unsubscribe` dan `TopicRouter` untuk semua kanal, tetapi langganan `exam:{eid}:staff` selalu ditolak dan tidak ada penggabungan otomatis `exam:{eid}:students`; pemeriksaan `exams:monitor` dengan `ExamRef` dan penggabungan peserta ditambahkan F1-08/F2-01; uji realtime F0-19 memakai kanal `user` dan `staff`; (b) F0-19 memeriksa `exams:monitor` atas sumber daya tenant (tanpa atribut dan cakupan ujian) sampai tabel ujian ada.
- Jawaban: (a). Langganan `exam:{eid}:staff` ditolak dan tidak ada penggabungan otomatis `exam:{eid}:students` di F0-19; pemeriksaan `exams:monitor` dengan `ExamRef` dan penggabungan peserta ditambahkan F1-08/F2-01.

## Q-085 · ANSWERED · 2026-12-15
- Tugas: F0-19
- Dokumen: BE §11.1 (tiket sekali pakai TTL 30 detik, `GETDEL`); BE §7.2 ("Kode baru hanya lewat perubahan dokumen ini") tidak memuat kode untuk tiket WebSocket yang salah, kedaluwarsa, atau sudah dipakai.
- Pertanyaan: Apa respons `GET /ws?ticket=…` bila tiket tidak sah, kedaluwarsa, sudah dipakai, atau sesinya sudah dicabut?
- Dampak bila salah: klien tidak tahu harus meminta tiket baru, me-refresh token, atau keluar; bisa terjadi loop sambung ulang.
- Opsi yang terlihat: (a) 401 dengan kode baru `ws_ticket_invalid` (ditambahkan pemilik produk ke BE §7.2); sesi yang sudah dicabut → 401 `session_revoked`; klien meminta tiket baru sekali, lalu menjalankan refresh bila gagal lagi; (b) 401 `token_expired` untuk semua kasus (klien refresh lalu meminta tiket baru).
- Jawaban: (a). Kode `ws_ticket_invalid` (401) ditambahkan pemilik produk ke BE §7.2; sesi dicabut → 401 `session_revoked`.

## Q-086 · ANSWERED · 2026-12-15
- Tugas: F0-19; memengaruhi F0-16
- Dokumen: BE §11.3 (`t:{tid}:staff` dan `platform:broadcast` otomatis untuk staf, syarat "Peran staf aktif"); BE §11.1 (`ConnCtx` memuat `active_roles`, `authz_epoch`); BE §9.8 (`authz_changed` hanya saat `tenants.authz_epoch` naik); F0-16 (`PUT /auth/session/roles` menaikkan `sessions.authz_epoch` tanpa event).
- Pertanyaan: Siapa yang dihitung "staf" untuk kanal staf, dan bagaimana koneksi WebSocket tahu bahwa peran aktif sesinya diganti?
- Dampak bila salah: setelah beralih dari peran staf ke peran lain, koneksi tetap menerima notifikasi staf (pelanggaran, perangkat) yang tidak lagi berhak diterimanya.
- Opsi yang terlihat: (a) staf = sesi punya minimal satu peran aktif selain peran sistem `siswa`; `PUT /auth/session/roles` mem-publish `authz_changed` (data `{}`) ke `t:{tid}:user:{uid}` setelah commit, sehingga koneksi pengguna itu mengevaluasi ulang langganannya dan frontend memuat ulang `me` seperti pada `authz_changed` tenant (FE §9); PRD 7.3 diperbarui pemilik produk; (b) staf = `users.role` bukan `siswa`, tetap selama koneksi; `PUT` tidak memberi tahu WebSocket dan frontend menyambung ulang setelah ganti peran.
- Jawaban: (a). Staf = sesi dengan minimal satu peran aktif selain `siswa`; `PUT /auth/session/roles` mem-publish `authz_changed` ke `t:{tid}:user:{uid}` setelah commit; PRD 7.3 diperbarui pemilik produk.

## Q-087 · ANSWERED · 2026-12-15
- Tugas: F0-19
- Dokumen: BE §11.1 (tiket acak 256-bit, TTL 30 detik, sekali pakai); PRD 9 (`POST /ws/ticket`, login); FE §10.1 langkah 1; ADR-0004 (tanpa base64). Status HTTP dan bentuk respons tidak didefinisikan.
- Pertanyaan: Apa status dan bentuk respons `POST /api/v1/ws/ticket`?
- Dampak bila salah: `ws-client` frontend dan gateway berbeda kontrak, sehingga realtime tidak pernah tersambung.
- Opsi yang terlihat: (a) 200 `{ "ticket": "<64 karakter hex>" }`, tanpa body request; tiket hanya berlaku di host tenant yang menerbitkannya; (b) 200 `{ "ticket", "expires_in": 30 }`; (c) bentuk lain.
- Jawaban: (a). `POST /api/v1/ws/ticket` → 200 `{ "ticket": "<64 karakter hex>" }`, tanpa body request; tiket hanya berlaku di host tenant penerbitnya.

## Q-088 · ANSWERED · 2026-12-15
- Tugas: F0-19
- Dokumen: PRD 7.1 (frame klien dibatasi `ping`, `subscribe`/`unsubscribe`, `ack`; langganan yang tidak berhak ditolak); BE §11.3; Q-044 (amplop frame klien); Q-084 (`exam:{eid}:staff` selalu ditolak di F0-19). Balasan server untuk langganan yang ditolak dan untuk frame yang tidak sah tidak didefinisikan.
- Pertanyaan: Apa yang dikirim server saat `subscribe` ditolak (kanal tenant lain, kanal tak dikenal, kanal ujian) dan saat frame klien tidak sah (bukan JSON, `type` tak dikenal, terlalu besar)?
- Dampak bila salah: halaman Live Monitoring menunggu event tanpa tahu langganannya ditolak, atau klien yang salah kirim frame diputus berulang-ulang.
- Opsi yang terlihat: (a) server membalas amplop `{ "type": "error", "topic": <topic dari frame, bila ada>, "at", "data": { "code": "forbidden" | "validation_failed" } }` (kode BE §7.2, tanpa `tenant_id`/`seq`) dan koneksi tetap terbuka; frame lebih dari 4 KiB → koneksi ditutup kode 1009; `ack` diterima tanpa efek sampai event yang memakainya ada (F2); PRD 7.3 diperbarui pemilik produk; (b) langganan ditolak dan frame tidak sah diabaikan tanpa balasan; (c) frame tidak sah → koneksi ditutup kode 1008.
- Jawaban: (a). Langganan ditolak atau frame tidak sah → amplop `{ "type": "error", "topic", "at", "data": { "code": "forbidden" | "validation_failed" } }`, koneksi tetap terbuka; frame > 4 KiB → tutup 1009; `ack` diterima tanpa efek sampai F2; PRD 7.3 diperbarui pemilik produk.

## Q-089 · ANSWERED · 2026-12-15
- Tugas: F0-19
- Dokumen: BE §11.7 dan PRD 7.4 (`ping` tiap 15 detik, presence TTL 45 detik); BE §11.1 (koneksi terikat `session_id`); PRD 7.3 (`force_logout` di kanal user); FE §8 (`force_logout`/`kick` mengakhiri sesi di klien). Balasan `ping`, batas diam koneksi, dan nasib koneksi saat sesinya dicabut tidak didefinisikan.
- Pertanyaan: Apakah server membalas `ping`, kapan koneksi yang diam ditutup, dan apakah server menutup koneksi yang sesinya dicabut?
- Dampak bila salah: koneksi mati (perangkat hilang sinyal) tetap memegang langganan, atau koneksi milik sesi yang sudah dicabut tetap menerima event staf.
- Opsi yang terlihat: (a) `ping` tidak dibalas (hanya memperbarui presence); koneksi tanpa frame klien selama 45 detik (= TTL presence) ditutup kode 1000; setelah meneruskan `force_logout` untuk sesi koneksi itu, atau bila evaluasi ulang menemukan sesi sudah dicabut, server menutup koneksi dengan kode 1000; umur koneksi tidak dibatasi masa berlaku access token; (b) server membalas `{ "type": "pong" }` dan klien yang menutup koneksi diam; sesi dicabut tidak menutup koneksi (klien yang keluar sendiri); (c) aturan lain.
- Jawaban: (a). `ping` tidak dibalas; tanpa frame klien 45 detik → tutup 1000; setelah `force_logout` untuk sesi koneksi itu atau sesi ditemukan dicabut → tutup 1000; umur koneksi tidak dibatasi access token.

## Q-090 · ANSWERED · 2026-12-15
- Tugas: F0-19
- Dokumen: Q-044 (`reconnect_hint` memakai amplop event); BE §11.4 (amplop `{type, tenant_id, topic, seq, at, data}`, `seq` per kanal); BE §19.4 langkah 3 (kirim `reconnect_hint`, berhenti menerima koneksi baru, tunggu maks. 60 detik, lalu berhenti); FE §10.1 langkah 4. `reconnect_hint` tidak dikirim lewat kanal, jadi `topic` dan `seq`-nya tidak terdefinisi; kode tutup untuk koneksi yang tersisa setelah 60 detik juga tidak.
- Pertanyaan: Apa isi `topic` dan `seq` pada `reconnect_hint`, dan dengan kode apa koneksi yang tersisa ditutup saat node berhenti?
- Dampak bila salah: klien menganggap `reconnect_hint` sebagai lompatan `seq` lalu mengambil snapshot, atau tidak menyambung ulang ke node lain.
- Opsi yang terlihat: (a) `{ "type": "reconnect_hint", "tenant_id", "topic": null, "seq": null, "at", "data": {} }`, tidak memengaruhi `seq` klien; koneksi yang tersisa setelah 60 detik ditutup kode 1001; PRD 7.3 diperbarui pemilik produk; (b) `topic` = `user:{uid}` dan `seq` diambil dari `INCR` kanal user; (c) bentuk lain.
- Jawaban: (a). `reconnect_hint` = `{ "type": "reconnect_hint", "tenant_id", "topic": null, "seq": null, "at", "data": {} }`; sisa koneksi setelah 60 detik ditutup 1001; PRD 7.3 diperbarui pemilik produk.

## Q-091 · ANSWERED · 2026-12-16
- Tugas: F0-24
- Dokumen: TASKLIST F0-24 (kriteria "E2E alur 1 (FE §19) lulus", bergantung F0-23, F0-11, F0-16); FE §19 alur 1 ("Login siswa → konflik perangkat → ajukan reset → disetujui pengawas → masuk"); Q-041 dan TASKLIST F2-11 (`request_reset`/`auto_retry`, `device_change_requests`, `login_reset_pending`/`login_reset_unavailable`/`device_request_rejected`, rute persetujuan pengawas dipindah ke F2-11, bergantung F0-15 dan F1-10); PRD PRC-09 (panel persetujuan pengawas); FE §8 (penanganan `force_logout`/`kick` mengirim antrean jawaban tertunda, yang baru ada di aplikasi ujian F1-13).
- Pertanyaan: Bagaimana F0-24 diselesaikan, padahal backend reset login, persetujuan pengawas, dan antrean jawaban yang dibutuhkan E2E alur 1 baru dibangun di F2-11, PRC-09, dan F1-13?
- Dampak bila salah: F0-24 dinyatakan selesai tanpa bukti alur reset login yang sebenarnya berjalan, sehingga siswa yang berganti perangkat saat ujian bisa terkunci; atau F0-24 tertahan sampai F2 dan halaman login tidak tersedia untuk tugas F1.
- Opsi yang terlihat: (a) F0-24 membangun halaman login, `ResetLoginModal`, `ApprovalWaitingModal` (semua kode FE §8, diuji uji komponen dengan API tiruan), penanganan `force_logout` (tanpa pengiriman antrean jawaban; `kick` memakai jalur yang sama saat event itu ada), dan `ActAsSwitcher`; Playwright + `@axe-core/playwright` dipasang dengan E2E yang didukung backend sekarang (login berhasil, `account_in_use` → `ResetLoginModal`, `force_logout` → kembali ke `/login`, ganti peran); E2E alur 1 penuh menjadi kriteria F2-11 (atau tugas UI persetujuan pengawas setelahnya), dan pengiriman antrean saat `force_logout` menjadi bagian F1-13; (b) F0-24 ditunda (dependensi ditambah F2-11 dan panel PRC-09); (c) E2E alur 1 dijalankan sekarang dengan backend tiruan (intersepsi rute Playwright).
- Jawaban: (a). F0-24 membangun halaman login, `ResetLoginModal`, `ApprovalWaitingModal` (semua kode FE §8, uji komponen dengan API tiruan), penanganan `force_logout` tanpa pengiriman antrean jawaban, dan `ActAsSwitcher`; Playwright + `@axe-core/playwright` dipasang dengan E2E yang didukung backend sekarang; E2E alur 1 penuh menjadi kriteria F2-11 (atau tugas UI persetujuan pengawas setelahnya); pengiriman antrean saat `force_logout` menjadi bagian F1-13.

## Q-092 · ANSWERED · 2026-12-16
- Tugas: F0-24, F2-11
- Dokumen: PRD 9 (`device_request_rejected` 403 "Permintaan ditolak; alasan di `details`"); PRD AUTH-06 ("penolakan menutup modal dengan alasannya"); FE §8 (`device_request_rejected` → modal tertutup, alasan ditampilkan). Nama field alasan di `details` tidak ditetapkan.
- Pertanyaan: Di field `details` mana alasan penolakan permintaan perangkat atau reset login dikirim?
- Dampak bila salah: frontend dan backend berbeda kontrak, sehingga siswa yang ditolak tidak melihat alasan dari pengawas.
- Opsi yang terlihat: (a) `details.reason` (string, boleh kosong), diisi F2-11 dari alasan yang dimasukkan pengawas; frontend menampilkannya bila tidak kosong, selain itu hanya pesan galat; (b) nama atau bentuk lain.
- Jawaban: (a). Alasan di `details.reason` (string, boleh kosong); F0-24 menampilkannya bila tidak kosong, F2-11 mengisinya.

## Q-093 · ANSWERED · 2026-12-16
- Tugas: F0-28; memengaruhi F0-25 (tab Peran), tugas peran kustom (P1)
- Dokumen: PRD 9 (`GET/POST/PATCH /admin/access/roles`, `PUT /admin/access/roles/:id/parents`); PRD 3.2 ("Peran kustom (P1) dibuat Admin Sekolah ... boleh mewarisi peran sistem"); PRD 3.8 (peran kustom di Tahap C, setelah GA); Q-055 (tenant hanya boleh mengubah izin normal/sensitif peran sistem). Tidak ada aturan yang membolehkan tenant mengubah nama atau hierarki peran sistem.
- Pertanyaan: Apakah F0-28 membuat `POST /admin/access/roles`, `PATCH /admin/access/roles/:id`, dan `PUT /admin/access/roles/:id/parents`, padahal di F0 hanya ada peran sistem?
- Dampak bila salah: fitur Tahap C (peran kustom) masuk F0 tanpa tinjauan, atau sekolah dapat mengubah hierarki peran sistem sehingga, misalnya, Pengawas mewarisi izin Operator.
- Opsi yang terlihat: (a) F0-28 hanya membuat `GET /admin/access/roles` dan `PUT /admin/access/roles/:id/permissions` (Q-055); `POST`, `PATCH`, dan `PUT …/parents` dibuat bersama tugas peran kustom (P1) dan TASKLIST diperbarui; (b) ketiganya dibuat sekarang dengan aturan: peran yang dibuat `is_system = false`, tidak boleh memuat izin terkunci dan tidak boleh mewarisi peran `is_locked`; `PATCH` hanya mengubah `name` peran non-sistem; `PUT …/parents` hanya untuk peran non-sistem (peran sistem → 403 `forbidden`); siklus → 409 `constraint_violation` `role_hierarchy_cycle` (BE §9.2).
- Jawaban: (a). F0-28 hanya membuat `GET /admin/access/roles` dan `PUT /admin/access/roles/:id/permissions`; `POST`, `PATCH`, dan `PUT …/parents` dibuat bersama tugas peran kustom (P1).

## Q-094 · ANSWERED · 2026-12-16
- Tugas: F0-28
- Dokumen: PRD 9 (`PUT /admin/access/roles/:id/permissions`); Q-055 (tenant boleh menambah atau mencabut izin normal dan sensitif, tidak izin terkunci); PRD 3.3 (izin terkunci hanya untuk peran sistem yang ditentukan platform); BE §7.2 (tidak ada kode khusus untuk izin terkunci). Bentuk body, perlakuan izin terkunci dalam `PUT` (ganti seluruh daftar), dan kode galatnya tidak didefinisikan.
- Pertanyaan: Apa bentuk dan aturan `PUT /admin/access/roles/:id/permissions`?
- Dampak bila salah: `PUT` yang tidak menyebut izin terkunci mencabut `access:manage` dari Admin Sekolah sehingga tidak ada yang bisa mengelola akses, atau izin terkunci bisa ditambahkan ke peran lain.
- Opsi yang terlihat: (a) body `{ "permission_keys": [...] }` = daftar lengkap izin langsung peran itu (bukan warisan); izin terkunci yang sudah dimiliki peran wajib tetap tercantum dan izin terkunci baru tidak boleh ditambahkan; perbedaan pada izin terkunci → 403 `forbidden` dengan `details.permission`; kunci di luar katalog atau ganda → 422 `validation_failed` (`permission_keys`: `invalid`); peran tidak ada → 404 `not_found`; respons 200 berbentuk satu peran seperti `GET /admin/access/roles` (Q-095); perubahan menaikkan `authz_epoch`, mem-publish `authz_changed`, dan dicatat di `audit_logs` (`access:manage`, `details.added`, `details.removed`); tanpa perubahan → 200 tanpa audit; (b) seperti (a) tetapi izin terkunci diabaikan (tidak perlu dicantumkan, tidak pernah berubah); menambah izin terkunci tetap 403 `forbidden`.
- Jawaban: (a). Body `{ "permission_keys": [...] }` = daftar lengkap izin langsung; izin terkunci yang dimiliki wajib tetap tercantum dan izin terkunci baru tidak boleh ditambahkan (perbedaan → 403 `forbidden`, `details.permission`); kunci di luar katalog atau ganda → 422; perubahan menaikkan `authz_epoch`, mem-publish `authz_changed`, dan diaudit (`details.added`, `details.removed`).

## Q-095 · ANSWERED · 2026-12-16
- Tugas: F0-28; memengaruhi F0-25
- Dokumen: PRD 9 (`GET /admin/access/permissions`, `GET /admin/access/roles`; paginasi cursor kecuali opsi *Semua* pada tabel kecil); BE §9.1, §9.2. Bentuk respons tidak didefinisikan.
- Pertanyaan: Apa bentuk respons `GET /admin/access/permissions` dan `GET /admin/access/roles`?
- Dampak bila salah: frontend tab *Peran* dan backend berbeda kontrak.
- Opsi yang terlihat: (a) keduanya tabel kecil tanpa paginasi. `GET /admin/access/permissions` → `{ "items": [{ "key", "sensitivity": "normal" | "sensitive" | "locked", "scopes": [jenis cakupan] }] }` urut kunci, dari katalog. `GET /admin/access/roles` → `{ "items": [{ "id", "key", "name", "is_system", "is_locked", "parents": [{ "id", "key", "name" }], "permissions": [kunci izin langsung], "inherited_permissions": [kunci izin dari junior, tanpa yang sudah langsung] }] }` urut prioritas peran (Q-072); (b) bentuk lain.
- Jawaban: (a).

## Q-096 · ANSWERED · 2026-12-16
- Tugas: F0-28; memengaruhi F0-25, F1-08, F2-xx (cakupan ujian/ruang/sesi)
- Dokumen: PRD 9 (`GET/POST/DELETE /admin/access/assignments`); PRD 3.8 (Tahap A di F0: "penugasan bercakupan tenant"; cakupan ujian/ruang/sesi di Tahap B, F2); PRD 3.4 dan Q-061 (prasyarat cakupan ruang/sesi, `prerequisite_scope`, di F1-08); BE §9.3; Q-077 (bentuk cakupan). Filter, bentuk body, dan respons tidak didefinisikan; tabel ujian, kelas, dan mapel belum ada.
- Pertanyaan: Apa bentuk ketiga rute penugasan, dan cakupan apa yang diterima `POST` di F0-28?
- Dampak bila salah: penugasan merujuk ujian, kelas, atau mapel yang tidak dapat diperiksa keberadaannya, atau frontend dan backend berbeda kontrak.
- Opsi yang terlihat: (a) `GET /admin/access/assignments?user_id=&role_id=&cursor=&limit=` (opsional; bawaan 50, maksimum 200), hanya penugasan yang belum kedaluwarsa, urut `username` lalu prioritas peran → `{ "items": [{ "id", "user": { "id", "username", "role" }, "role": { "id", "key", "name" }, "scope" (bentuk Q-077), "valid_from", "valid_until", "granted_by": { "id", "username" } | null, "created_at" }], "next_cursor" }`. `POST` body `{ "user_id", "role_id", "scope": { "type": "tenant" }, "valid_from"?, "valid_until"? }` → 201 satu item; di F0-28 hanya `scope.type = tenant`, jenis lain → 422 `validation_failed` (`scope`: `invalid`) sampai tugas yang membuat tabel rujukannya (F1-01, F1-08, F2); `valid_from` bawaan sekarang. `DELETE /admin/access/assignments/:id` → 204. Galat batasan memakai `constraint_violation` F0-13 (Q-061); (b) bentuk lain.
- Jawaban: (a). Di F0-28 `POST` hanya menerima `scope.type = tenant`; jenis lain → 422 `validation_failed` (`scope`: `invalid`) sampai tugas pembuat tabel rujukannya.

## Q-097 · ANSWERED · 2026-12-16
- Tugas: F0-28; memengaruhi F0-25 (tab Batasan)
- Dokumen: PRD 9 (hanya `GET /admin/access/constraints`); PRD 3.4 ("Batas atas jumlah Admin dapat diatur"; SSD pembuat paket ↔ Pengawas "Ya, bawaan mati"); BE §9.5; use case `SetRoleMaxActive` F0-13 tanpa rute. Bentuk respons tidak didefinisikan, dan tidak ada rute untuk mengubah batasan yang menurut PRD dapat diubah tenant.
- Pertanyaan: Apa bentuk `GET /admin/access/constraints`, dan apakah F0-28 membuat rute untuk mengubah batas atas kardinalitas?
- Dampak bila salah: tab Batasan tidak dapat dibangun, atau rute ubah batasan dibuat tanpa ada di PRD 9.
- Opsi yang terlihat: (a) `{ "sod": [{ "id", "kind": "ssd" | "dsd", "roles": [{ "id", "key", "name" }], "max_count", "enabled", "is_system", "constraint": nama Q-061 }], "cardinality": [{ "role": { "id", "key", "name" }, "min_active", "max_active" | null, "active_count" }] }` tanpa paginasi; F0-28 hanya membuat `GET`; rute ubah batasan (batas atas Admin, SSD opsional) dibuat setelah pemilik produk menambahkannya ke PRD 9; (b) seperti (a), ditambah `PATCH /admin/access/constraints/cardinality/:role_id` body `{ "max_active": int | null }` memakai `SetRoleMaxActive`; pemilik produk menambahkannya ke PRD 9.
- Jawaban: (a). Hanya `GET`; rute ubah batasan dibuat setelah pemilik produk menambahkannya ke PRD 9.

## Q-098 · ANSWERED · 2026-12-16
- Tugas: F0-28; memengaruhi F0-25 (tab Kebijakan), F2-xx (ABAC-05 s.d. 07)
- Dokumen: PRD 9 (`GET/PATCH /admin/access/policies` "mode off/shadow/enforce, parameter"); PRD 3.8 (parameter template di Tahap C); BE §9.7 (`authz_policies(policy_id, mode, params, version)`, ABAC-01 s.d. 04 terkunci `enforce`); Q-069 (`SetPolicyMode` tanpa rute: terkunci → `forbidden`, tak dikenal → `not_found`); TASKLIST F0-25 ("tab Kebijakan menampilkan mode (ubah mode menyusul Tahap B/C)"). Di F0 semua kebijakan (BASE, ABAC-01 s.d. 04) terkunci dan belum ada kebijakan berparameter.
- Pertanyaan: Apa bentuk `GET`/`PATCH /admin/access/policies`, dan apakah `PATCH` dibuat sekarang walaupun semua kebijakan F0 terkunci?
- Dampak bila salah: rute ubah mode yang belum dapat dipakai menjadi beban, atau tugas F2 harus mengubah kontrak yang sudah dipakai frontend.
- Opsi yang terlihat: (a) `GET` → `{ "items": [{ "id", "mode", "default_mode", "locked", "params": {} }] }` urut ID, termasuk BASE; `PATCH /admin/access/policies/:id` body `{ "mode" }` memakai `SetPolicyMode` (terkunci → 403 `forbidden` dengan `details.policy_id`, tak dikenal → 404 `not_found`) → 200 satu item; `params` dalam body → 422 `validation_failed` (`params`: `invalid`) sampai ada kebijakan berparameter; diuji dengan kebijakan uji tak terkunci seperti di F0-14; (b) F0-28 hanya membuat `GET`; `PATCH` dibuat bersama ABAC-05 s.d. 07 (F2) dan TASKLIST diperbarui.
- Jawaban: (a). `GET` dan `PATCH /admin/access/policies/:id` (body `{ "mode" }`, memakai `SetPolicyMode`); `params` dalam body → 422 sampai ada kebijakan berparameter.

## Q-099 · ANSWERED · 2026-12-17
- Tugas: F0-18; memengaruhi F0-25
- Dokumen: BE §8.1 (alur login dimulai `TenantResolver → tenant`), §8.3 (`tid` tidak ada untuk pengguna platform), §5.2 langkah 2; PRD 9 (tidak ada rute login platform); tabel `sessions` bertenant (FK ke `users`, RLS)
- Pertanyaan: Bagaimana Super Admin dan Support Platform login di host konsol (`admin.goschool.id`)?
- Dampak bila salah: rute `/platform` tidak dapat diotorisasi, atau sesi pengguna platform tercampur dengan tabel tenant.
- Opsi yang terlihat: (a) rute yang sama (`POST /api/v1/auth/login`, `/auth/refresh`, `/auth/logout`) bercabang menurut konteks host: di host konsol memverifikasi `platform_users` (argon2id, kunci 15 menit setelah 5 kali salah seperti AUTH-02), sesi disimpan di tabel platform baru `platform_sessions` (kolom seperti `sessions` tanpa `tenant_id` dan perangkat), token tanpa `tid` dan tanpa klaim baru (peran dibaca dari `platform_users` per request), login dicatat di `platform_audit_logs`; MFA wajib menyusul AUTH-12 (P1); (b) rute terpisah `/api/v1/platform/auth/*` dengan perilaku yang sama.
- Jawaban: (a). Rute `/auth/*` yang sama bercabang menurut host; di host konsol memverifikasi `platform_users` (argon2id, kunci 15 menit setelah 5 kali salah), sesi di `platform_sessions`, token tanpa `tid` dan tanpa klaim baru, login dicatat di `platform_audit_logs`; MFA menyusul AUTH-12.

## Q-100 · ANSWERED · 2026-12-17
- Tugas: F0-18; memengaruhi F0-25
- Dokumen: PRD 9 (kolom peran rute platform: "Super Admin", "Super Admin / Support"); PRD 3.2; BE §9 (katalog izin dan skema Cedar hanya untuk tenant, Q-006); registri rute `.perm(...)` dan matriks `tests/authz` (setiap rute wajib punya kasus izin)
- Pertanyaan: Bagaimana rute `/api/v1/platform/*` diotorisasi?
- Dampak bila salah: Support dapat membuat atau menangguhkan tenant, atau rute platform lolos tanpa pemeriksaan matriks.
- Opsi yang terlihat: (a) pemeriksaan peran platform tetap di kode, tanpa katalog izin tenant dan tanpa Cedar: registri rute mendapat penanda peran platform (`SuperAdmin` untuk `GET/POST /platform/tenants` dan `PATCH /platform/tenants/:id`; `Support` untuk `POST /platform/tenants/:id/impersonate`, Super Admin mewarisi Support); rute platform hanya dilayani di host konsol; penolakan 403 `forbidden` dicatat di `platform_audit_logs`; matriks uji diperluas dengan kasus peran platform; (b) izin `platform:*` ditambahkan ke katalog dan skema Cedar dengan entitas pengguna platform.
- Jawaban: (a). Peran platform diperiksa di kode lewat penanda registri rute (`SuperAdmin` untuk CRUD tenant, `Support` untuk impersonasi, Super Admin mewarisi Support), hanya di host konsol; penolakan 403 `forbidden` dicatat di `platform_audit_logs`; matriks uji diperluas.

## Q-101 · ANSWERED · 2026-12-17
- Tugas: F0-18; memengaruhi F0-25, F0-28 (peran sistem)
- Dokumen: PRD 3.2 (Support: "Lihat data tenant lewat impersonasi"), PRD 3.4 (DSD: sesi impersonasi hanya mengaktifkan peran Support), PLT-04; BE §5.5 (`ezcbt_app`, konteks tenant, peran aktif Support), §8.3 (`imp`), §9.2 (peran platform tidak ada di `roles` tenant), §9.6 ABAC-04 (`principal.impersonating`)
- Pertanyaan: Izin apa yang dimiliki peran Support di dalam tenant, dan bagaimana token impersonasi diterbitkan dan dikenali?
- Dampak bila salah: staf platform dapat mengubah data sekolah saat impersonasi, atau impersonasi tidak dapat membaca apa pun.
- Opsi yang terlihat: (a) provisioning (dan `ezcbt-migrator seed-system-roles` untuk tenant lama) men-seed peran sistem terkunci `support` per tenant berisi semua izin baca (`*:view`, `exams:monitor`, `access:review`); peran itu tidak dapat ditugaskan ke pengguna tenant (`AssignRole` menolak dengan `constraint_violation`, `ssd_platform_tenant`) dan izinnya tidak dapat diubah lewat API Kontrol Akses; `POST /platform/tenants/:id/impersonate` dengan body `{ "reason" }` (wajib) membuat baris `impersonation_sessions` yang berakhir tepat 60 menit kemudian (tidak dapat diperpanjang) dan mengembalikan access token tenant (`sub` = ID pengguna platform, `tid`, `imp`; tanpa refresh token dan tanpa baris `sessions`); extractor `Principal` mengenali `imp`, menolak sesi yang sudah berakhir (401 `session_revoked`), lalu memasang `impersonating = true` dan peran aktif `support` saja (DSD `dsd_impersonation`); rute untuk mengakhiri lebih awal tidak dibuat di F0-18; (b) Support juga mendapat izin tulis tertentu (sebutkan).
- Jawaban: (a). Peran sistem terkunci `support` per tenant berisi izin baca (`*:view`, `exams:monitor`, `access:review`), tidak dapat ditugaskan (`ssd_platform_tenant`) dan tidak dapat diubah lewat API Kontrol Akses; impersonasi dengan `reason` wajib, berakhir tepat 60 menit, token tenant (`sub` pengguna platform, `tid`, `imp`) tanpa refresh token; hanya peran `support` aktif (`dsd_impersonation`); tanpa rute akhiri dini di F0-18.

## Q-102 · ANSWERED · 2026-12-17
- Tugas: F0-18; memengaruhi F0-25, PLT-02
- Dokumen: PRD 4.4 (wizard: profil, logo, kepala sekolah, zona waktu, jenjang, tahun ajaran, admin pertama), PLT-01; PRD 9 (`POST /platform/tenants`); TASKLIST F0-18 ("provisioning manual (seed peran, batasan, pengaturan, admin pertama)"); BE §5.5 (`ezcbt_platform` tidak dapat menulis tabel tenant)
- Pertanyaan: Apa isi `POST /platform/tenants`, dan bagaimana password admin pertama diserahkan?
- Dampak bila salah: password admin pertama bocor, atau tenant tertinggal setengah jadi dan tidak dapat login.
- Opsi yang terlihat: (a) body: `slug`, `npsn`, `name`, `timezone`, `education_level`, `plan_id`, `admin_username`; logo, kepala sekolah, dan tahun ajaran diisi Admin Sekolah lewat pengaturan (tugas pengaturan); server membuat password acak admin pertama dan mengembalikannya sekali di respons 201 (hanya hash yang disimpan, tidak pernah di-log); urutan: tenant + subdomain bawaan + DEK (role `ezcbt_platform`), lalu `tenant_settings` bawaan, peran sistem, batasan sistem, akun admin dan penugasan `admin_sekolah` dalam satu transaksi tenant (`ezcbt_app`); bila langkah tenant gagal, baris tenant dan subdomain dihapus kembali dan respons 500; (b) Super Admin mengisi password admin pertama di body.
- Jawaban: (a). Body `slug`, `npsn`, `name`, `timezone`, `education_level`, `plan_id`, `admin_username`; password acak admin pertama dikembalikan sekali di respons 201; seed tenant dalam satu transaksi `ezcbt_app`; bila gagal, tenant dan subdomain dihapus kembali dan respons 500.

## Q-103 · ANSWERED · 2026-12-17
- Tugas: F0-18
- Dokumen: PRD 3.4 (kardinalitas "minimal 2 Super Admin Platform"), PRD 3.2; PRD 9 (tidak ada rute pengelolaan pengguna platform); TASKLIST F0-18 (penerimaan, Q-059); Q-057 (perintah migrator untuk seed)
- Pertanyaan: Lewat apa pengguna platform dibuat, diubah perannya, dan dinonaktifkan, dan kapan aturan minimal 2 Super Admin ditegakkan?
- Dampak bila salah: tidak ada Super Admin pertama untuk masuk ke konsol, atau Super Admin terakhir dapat dinonaktifkan sehingga platform kehilangan pengelola.
- Opsi yang terlihat: (a) subperintah `ezcbt-migrator platform-user add | set-role | deactivate` dengan `DATABASE_URL` role `ezcbt_platform` (password dibaca dari stdin, tidak dari argumen), dicatat di `platform_audit_logs` dengan pelaku sistem; aturan minimal 2 Super Admin aktif ditegakkan saat menonaktifkan atau menurunkan Super Admin (ditolak `cardinality_min_active`), bukan saat pembuatan awal; rute pengelolaan di konsol menyusul; `make dev-seed` membuat dua Super Admin dan satu Support sintetis; (b) rute API `/platform/users` (`GET`, `POST`, `PATCH`) dibuat di F0-18.
- Jawaban: (a). `ezcbt-migrator platform-user add | set-role | deactivate` (role `ezcbt_platform`, password dari stdin), dicatat dengan pelaku sistem; minimal 2 Super Admin aktif ditegakkan saat menonaktifkan atau menurunkan (`cardinality_min_active`); `make dev-seed` membuat dua Super Admin dan satu Support sintetis.

## Q-104 · ANSWERED · 2026-12-17
- Tugas: F0-18; memengaruhi F0-25
- Dokumen: PRD PLT-01, 4.4 (trial → aktif → ditangguhkan → diakhiri); PRD 9 (`PATCH /platform/tenants/:id`); BE §5.2 langkah 4 dan 7 (cache `host:{host}`, 410 untuk `terminated`), §7.2 (`invalid_transition` hanya bersumber mesin status peserta)
- Pertanyaan: Kolom apa yang dapat diubah lewat `PATCH /platform/tenants/:id`, transisi status mana yang sah, dan apa kode galat untuk transisi tidak sah?
- Dampak bila salah: tenant yang sudah diakhiri dapat dihidupkan kembali, atau tenant yang ditangguhkan tetap dilayani penuh karena cache host basi.
- Opsi yang terlihat: (a) `name`, `timezone`, `education_level`, `plan_id`, `status` (`slug` dan `npsn` tetap); transisi sah: `trial → active | suspended | terminated`, `active → suspended | terminated`, `suspended → active | terminated`; `terminated` final; transisi lain 409 `invalid_transition` (sumber kode di BE §7.2 diperluas lewat PR dokumen terpisah); setiap perubahan menghapus kunci cache `host:*` milik tenant itu dan tercatat di `platform_audit_logs`; (b) `PATCH` hanya mengubah `status`.
- Jawaban: (a). `PATCH` mengubah `name`, `timezone`, `education_level`, `plan_id`, `status`; transisi sah `trial → active | suspended | terminated`, `active → suspended | terminated`, `suspended → active | terminated`, `terminated` final; selain itu 409 `invalid_transition`; cache `host:*` tenant dihapus dan perubahan dicatat di `platform_audit_logs`.

## Q-105 · ANSWERED · 2026-12-17
- Tugas: F0-18; memengaruhi F0-25 (banner impersonasi, profil konsol)
- Dokumen: PRD 9 (`GET /auth/me`, `POST /auth/logout`, `POST /ws/ticket`: "Login"); PLT-04 (banner di layar); BE §9.4 (`/auth/session/roles`); Q-099, Q-101 (token pengguna platform tanpa `tid`; token impersonasi tanpa baris `sessions`, pengguna tidak ada di `users`)
- Pertanyaan: Bagaimana rute terautentikasi (`/auth/me`, `/auth/session/roles`, `/auth/logout`, `/ws/ticket`) menjawab token pengguna platform dan token impersonasi?
- Dampak bila salah: konsol dan banner impersonasi (F0-25) tidak punya sumber data, atau rute ini menjawab 500 karena pengguna tidak ada di `users`.
- Opsi yang terlihat: (a) di host konsol: `/auth/me` mengembalikan `user` (`role` = `super_admin_platform` atau `support_platform`) dengan `roles` dan `permissions` kosong, `/auth/logout` mencabut `platform_sessions`, `/auth/session/roles` dan `/ws/ticket` 404 seperti rute tenant lain; saat impersonasi: `/auth/me` mengembalikan `user` pengguna platform dengan `role` = `support`, peran `support` aktif, izin peran itu, dan kolom baru `impersonation: { "ends_at" }` untuk banner; `GET /auth/session/roles` mengembalikan peran `support`; `PUT` ditolak 409 `constraint_violation` (`dsd_impersonation`); `/auth/logout` 204 tanpa efek (token dibuang klien); `/ws/ticket` 403 `forbidden`; (b) F0-18 menolak semua rute itu untuk kedua jenis token dengan 403 `forbidden`, dan F0-25 menentukan kebutuhannya.
- Jawaban: (a). Di host konsol `/auth/me` mengembalikan pengguna platform (`role` = peran platform, `roles` dan `permissions` kosong), `/auth/logout` mencabut `platform_sessions`, `/auth/session/roles` dan `/ws/ticket` 404; saat impersonasi `/auth/me` mengembalikan pengguna platform dengan `role` = `support`, peran `support` aktif, izinnya, dan `impersonation: { "ends_at" }`; `PUT /auth/session/roles` 409 `constraint_violation` (`dsd_impersonation`); `/auth/logout` 204 tanpa efek; `/ws/ticket` 403 `forbidden`.

## Q-106 · ANSWERED · 2026-12-17
- Tugas: F0-18; memengaruhi F0-25 (form buat tenant)
- Dokumen: PRD 9 (rute platform tidak memuat daftar paket); Q-102 (body `POST /platform/tenants` memuat `plan_id`); tabel `plans` (F0-05, port `TenantRegistry::list_plans` sudah ada)
- Pertanyaan: Dari mana konsol mendapat daftar paket untuk mengisi `plan_id`?
- Dampak bila salah: form buat tenant di F0-25 tidak dapat memilih paket, atau ID paket ditanam di frontend.
- Opsi yang terlihat: (a) rute baru `GET /api/v1/platform/plans` (Super Admin) mengembalikan `id`, `code`, `name`, dan batas paket; (b) body `POST /platform/tenants` memakai `plan` berisi kode paket (`starter`, `pro`, `enterprise`) sebagai ganti `plan_id`, tanpa rute baru.
- Jawaban: (a). `GET /api/v1/platform/plans` (Super Admin) mengembalikan `id`, `code`, `name`, dan batas paket.

## Q-107 · ANSWERED · 2026-12-18
- Tugas: F0-25
- Dokumen: FE §8 (access token hanya di memori, sesi dipulihkan lewat cookie refresh per host); Q-101 (token impersonasi tanpa refresh token, berlaku di host tenant); FE §4 (konsol di `PLATFORM_CONSOLE_HOST`, tenant di host tenant)
- Pertanyaan: Bagaimana konsol menyerahkan access token impersonasi (diterbitkan di host konsol) ke aplikasi di host tenant, yang berbeda origin dan tidak dapat memakai cookie refresh?
- Dampak bila salah: token impersonasi bocor lewat URL, riwayat browser, header `Referer`, atau log server; atau impersonasi tidak dapat dipakai sama sekali.
- Opsi yang terlihat: (a) konsol membuka tab baru `https://<default_host>/impersonate` dengan `window.open`; halaman itu mengirim `postMessage` "siap" ke `window.opener`, konsol membalas token dengan `targetOrigin` = origin tenant itu, halaman tenant memeriksa `event.origin` = host konsol dari `GET /bootstrap`, menyimpan token di memori, lalu masuk `/admin`; token tidak pernah ada di URL; muat ulang tab atau token kedaluwarsa = sesi impersonasi selesai (kembali ke konsol, tanpa ke `/login` tenant); (b) token dikirim di fragmen URL (`/impersonate#token=…`), dibaca lalu dihapus dengan `history.replaceState`; (c) rute backend baru untuk menukar kode sekali pakai berumur pendek dengan token di host tenant.
- Jawaban: (a). Konsol membuka tab `https://<default_host>/impersonate` dengan `window.open`; halaman tenant mengirim `postMessage` "siap" ke `window.opener`, konsol membalas token dengan `targetOrigin` = origin tenant, halaman tenant memeriksa `event.origin` = host konsol dari `GET /bootstrap`, menyimpan token di memori, lalu masuk `/admin`; token tidak pernah ada di URL; muat ulang tab atau token kedaluwarsa = sesi impersonasi selesai.

## Q-108 · ANSWERED · 2026-12-18
- Tugas: F0-25
- Dokumen: PRD 3.7 dan FE §9 (tab Penugasan, Tinjauan Akses "Y bisa apa", dan Simulasi memilih pengguna); PRD 9 (belum ada rute daftar staf; `/admin/system-users` dan guru/staf menyusul F1-03); OpenAPI F0-28 (`ScopeRequest` hanya `type`; daftar ujian, kelas, mapel, ruang menyusul F1-01/F1-08)
- Pertanyaan: Dari mana UI Kontrol Akses mendapat daftar pengguna untuk dipilih, dan cakupan apa yang dapat dipilih saat membuat penugasan di F0-25?
- Dampak bila salah: Admin Sekolah tidak dapat memilih pengguna Y atau penerima penugasan, atau UI harus meminta UUID pengguna; atau penugasan bercakupan dibuat dengan ID yang ditanam.
- Opsi yang terlihat: (a) di F0-25 pemilih pengguna diisi dari pengguna yang muncul di `GET /admin/access/assignments` (semua halaman, dicari di klien menurut username), sehingga pengguna tanpa penugasan belum dapat dipilih sampai rute daftar staf F1-03 ada; penugasan baru hanya bercakupan `tenant`, dan cakupan ujian/kelas/mapel/ruang ditampilkan di daftar tetapi pembuatannya menyusul bersama data master F1; (b) rute baru `GET /admin/access/users?q=` (`access:review` atau `access:manage`) mengembalikan `id`, `username`, `role`, `status` dengan cursor, ditambahkan di F0-25; cakupan sama seperti (a).
- Jawaban: (a). Pemilih pengguna diisi dari pengguna di `GET /admin/access/assignments` (semua halaman, dicari di klien menurut username); pengguna tanpa penugasan menunggu rute daftar staf F1-03; penugasan baru hanya bercakupan `tenant`, cakupan lain ditampilkan di daftar dan pembuatannya menyusul bersama data master F1.

## Q-109 · ANSWERED · 2026-12-18
- Tugas: F1-03.1, F1-03.2 (dipecah di F0-26); memengaruhi F1-15.2 dan pemilih pengguna Kontrol Akses (Q-108)
- Dokumen: PRD MST-08 (guru dan staf: CRUD dan import Excel dengan upsert); PRD SET-05 (pengguna sistem: kelola admin/operator/guru); PRD 9 (hanya `/admin/system-users` di baris Pengaturan dengan izin "Admin", tanpa rute guru/staf di baris Master); katalog izin (`users:view`, `users:manage`, `master:manage`)
- Pertanyaan: Rute dan izin apa untuk CRUD dan import guru/staf (MST-08)? Apakah sama dengan `/admin/system-users` (SET-05), dan izin mana yang dipakai (`users:manage` atau `master:manage`)?
- Dampak bila salah: rute dan izin yang ditebak harus diubah bersama tes otorisasi dan UI; Operator bisa mendapat atau kehilangan akses kelola akun staf yang tidak dimaksud.
- Opsi yang terlihat: (a) satu sumber `/admin/system-users` untuk MST-08 dan SET-05 (CRUD dan `POST /admin/system-users/import`) dengan `users:view` / `users:manage`; (b) rute master terpisah (misalnya `/admin/staff` dengan `master:*`) untuk data guru/staf, sedangkan `/admin/system-users` (`users:manage`) hanya untuk akun dan perannya.
- Jawaban: (a) — pemilik produk, 2026-12-25.

## Q-110 · ANSWERED · 2026-12-18
- Tugas: F1-01.1
- Dokumen: PRD MST-07 ("tahun ajaran sebagai entitas; tepat satu aktif per tenant; dipakai kop dokumen"); PRD 8 (tabel `academic_years` tanpa rincian kolom; konvensi `deleted_at` untuk tabel yang bisa dihapus pengguna); PRD 9 (`/admin/academic-years`, `master:*`, tanpa rincian metode); PRD 12 tabel migrasi v1.x ("Tahun Pelajaran / Tahun Ajaran (teks)" menjadi entitas, yang terbaru ditandai aktif); PRD 4.6 ("tahun ajaran aktif" sebagai pengaturan tenant); BE §10.2 ("tanggal tanpa jam (misalnya tahun ajaran) memakai `date`"); BE §10.5
- Pertanyaan: (1) Kolom apa yang dimiliki `academic_years` selain konvensi PRD 8: hanya nama (misalnya `2026/2027`), atau juga tanggal mulai dan selesai (BE §10.2)? Apakah nama wajib berformat `YYYY/YYYY` dan unik per tenant? (2) Bagaimana tahun ajaran diaktifkan: lewat `PATCH /admin/academic-years/{id}` (`is_active: true`) atau rute khusus? (3) Bolehkah tahun ajaran dihapus (soft delete), dan bagaimana dengan yang sedang aktif? (4) Apakah tahun ajaran pertama yang dibuat otomatis aktif, dan bolehkah tenant tidak punya tahun ajaran aktif setelah punya satu?
- Dampak bila salah: kolom dan rute harus diubah lewat migrasi expand–contract; kop dokumen (ADM-06) dan perhitungan siswa aktif per tahun ajaran (PRD 4.5) bergantung pada bentuk data ini.
- Opsi yang terlihat: (a) `name` (`YYYY/YYYY`, tahun kedua = tahun pertama + 1, unik per tenant di antara yang belum dihapus), `start_date`, `end_date` (`date`, mulai < selesai), `is_active`; aktivasi lewat `PATCH` dengan `is_active: true` yang menonaktifkan yang lain dalam transaksi yang sama, sedangkan `is_active: false` ditolak (aktifkan tahun lain); tahun pertama otomatis aktif; soft delete, tahun aktif tidak dapat dihapus; galat lewat `validation_failed` per field. (b) Sama dengan (a) tanpa `start_date` / `end_date`, mengikuti teks v1.x; tanggal ditambahkan nanti bila penagihan (PLT-10) membutuhkannya. (c) Tanpa penghapusan sama sekali (hanya tambah, ubah, aktifkan).
- Jawaban: (a) — dijawab pemilik produk 2026-12-18. `name` berformat `YYYY/YYYY` (tahun kedua = tahun pertama + 1), unik per tenant di antara yang belum dihapus; `start_date` < `end_date` (`date`); `is_active`. Aktivasi lewat `PATCH /admin/academic-years/{id}` dengan `is_active: true` yang menonaktifkan yang lain dalam transaksi yang sama; `is_active: false` ditolak. Tahun pertama otomatis aktif. Soft delete; tahun aktif tidak dapat dihapus. Galat lewat `validation_failed` per field.

## Q-111 · ANSWERED · 2026-12-18
- Tugas: F1-01.2
- Dokumen: PRD MST-04 ("kode unik (otomatis kapital dan tanda hubung), jurusan, tingkat; pengelompokan mengikuti jenjang tenant"); PRD 8 (`classes.class_code` unik per tenant, `grade_level`, `major`; konvensi `deleted_at`); PRD 9 (`/admin/classes`, `master:*`); PRD 4.6 dan `tenant_settings.grade_levels` (NULL = mengikuti jenjang: SD 1–6, SMP 7–9, SMA/SMK 10–12); TASKLIST F1-01.2 ("kode dinormalisasi sebelum disimpan dan diperiksa keunikannya")
- Pertanyaan: (1) Aturan normalisasi kode kelas yang tepat: huruf kapital saja, atau juga spasi menjadi tanda hubung? Karakter apa yang boleh, dan berapa panjang maksimum? (2) Apakah `major` wajib (SD/SMP umumnya tanpa jurusan), dan apakah ikut dinormalisasi? (3) Apakah `grade_level` wajib dan harus termasuk tingkat tenant (`grade_levels` atau bawaan jenjang)? (4) Apakah ada kolom nama tampilan selain `class_code`? (5) Apakah kelas terikat ke tahun ajaran (`academic_year_id`)? PRD 8 tidak menyebutnya. (6) Bolehkah kelas dihapus (soft delete), dan bagaimana bila masih dipakai siswa (F1-02.1) atau ujian (F1-08.2)?
- Dampak bila salah: kode kelas menjadi kunci import siswa (MST-02) dan peserta ujian (EXM-05); aturan normalisasi yang berbeda dari v1.x membuat import gagal atau menghasilkan kelas ganda, dan menambah `academic_year_id` belakangan butuh migrasi expand–contract.
- Opsi yang terlihat: (a) `class_code`: spasi di awal/akhir dibuang, huruf kapital, setiap deret spasi atau garis bawah menjadi satu `-`, hanya `A–Z`, `0–9`, `-`, tanpa `-` di awal/akhir atau berurutan, 1–32 karakter, unik per tenant di antara yang belum dihapus (dibandingkan setelah normalisasi); `major` opsional, teks bebas dipangkas, maks. 64 karakter, tidak dinormalisasi; `grade_level` wajib dan harus termasuk tingkat tenant saat dibuat/diubah; tanpa kolom nama dan tanpa `academic_year_id`; soft delete, sedangkan penolakan kelas yang masih dipakai ditambahkan oleh tugas yang membuat rujukannya (F1-02.1, F1-08.2); urutan daftar `grade_level` lalu `class_code`. (b) Sama dengan (a), tetapi kelas terikat ke tahun ajaran (`academic_year_id` wajib, kode unik per tahun ajaran). (c) Normalisasi hanya kapital (spasi ditolak sebagai `invalid`).
- Jawaban: (a) — pemilik produk, 2026-12-18.

## Q-112 · ANSWERED · 2026-12-18
- Tugas: F1-01.3
- Dokumen: PRD MST-09 ("Mata pelajaran dan Jenis Ujian (dengan kode, misalnya `PSAT`)"); PRD QB-01 (kode paket `MAPEL-TINGKAT-JENIS-NNN`, misalnya `BING-X-PSAT-001`); PRD 4.4 butir 2 (seed otomatis "jenis ujian umum"); PRD 8 (`subjects`, `exam_types` tanpa rincian kolom); PRD 9 (`/admin/subjects`, `/admin/exam-types`, `master:*`); TASKLIST F1-01.3 ("CRUD dengan soft delete; kode tersedia untuk pola kode paket QB-01")
- Pertanyaan: (1) Kolom apa saja selain kode: apakah cukup `code` dan `name` untuk keduanya? (2) Aturan kode: karena `-` adalah pemisah di pola QB-01, apakah kode hanya boleh `A–Z` dan `0–9` (dinormalisasi ke kapital), dan berapa panjang maksimumnya? Apakah kode unik per tenant? (3) Apakah nama wajib, unik, dan berapa panjang maksimumnya? (4) Bolehkah kode diubah setelah dibuat, mengingat kode paket soal yang sudah terbentuk memuatnya? (5) Apakah F1-01.3 juga men-seed "jenis ujian umum" saat provisioning tenant (PRD 4.4), dan bila ya, daftarnya apa? Tidak ada tugas lain yang menyebut seed ini. (6) Bagaimana penghapusan mapel atau jenis ujian yang masih dipakai paket soal atau ujian?
- Dampak bila salah: kode menjadi bagian kode paket QB-01 dan kop ekspor (RES-07); kode dengan `-` membuat kode paket ambigu, dan mengubah aturan setelah paket dibuat butuh migrasi data. Daftar seed yang dikarang bisa berbeda dari kebiasaan sekolah.
- Opsi yang terlihat: (a) Kedua tabel: `code` dan `name`. `code` dipangkas lalu dijadikan kapital, hanya `A–Z` dan `0–9` (spasi atau `-` ditolak sebagai `invalid`), 1–10 karakter, unik per tenant di antara yang belum dihapus; `name` wajib, dipangkas, 1–100 karakter, tidak harus unik. Kode boleh diubah; kode paket yang sudah terbentuk tidak ikut berubah. Tanpa seed di F1-01.3: daftar "jenis ujian umum" dari pemilik produk dikerjakan sebagai tindak lanjut provisioning. Soft delete; penolakan untuk yang masih dipakai ditambahkan oleh tugas yang membuat rujukannya (F1-05.1, F1-08.1). Daftar diurutkan menurut kode. (b) Sama dengan (a), tetapi kode tidak dapat diubah setelah dibuat. (c) Sama dengan (a), ditambah seed jenis ujian umum di F1-01.3 dengan daftar dari pemilik produk.
- Jawaban: (a) — pemilik produk, 2026-12-18.

## Q-113 · ANSWERED · 2026-12-18
- Tugas: F1-01.4
- Dokumen: PRD MST-06 ("Sesi Ujian dan Ruang Ujian menjadi entitas master (nama, kapasitas, urutan alami), bukan diturunkan dari isian siswa"); PRD MST-05 (sesi/ruang baru bisa diketik di form siswa); PRD EXM-06 (waktu mulai/selesai per sesi ada di jadwal ujian); PRD 8 (`exam_session_slots`, `rooms` tanpa rincian kolom); PRD 9 (`/admin/session-slots`, `/admin/rooms`, `master:*`) dan tabel migrasi ("nilai unik per sekolah"); TASKLIST F1-01.4 ("Daftar diurutkan alami (Sesi 1, 2, … 10)")
- Pertanyaan: (1) Apakah kedua entitas punya `name` dan `capacity`, atau hanya ruang yang punya kapasitas? (2) Apakah `capacity` wajib, berapa rentangnya, dan apakah di F1-01.4 hanya disimpan (tidak dibandingkan dengan jumlah siswa)? (3) Aturan nama: panjang maksimum, dan apakah "unik per sekolah" berarti unik tanpa membedakan huruf besar/kecil ("Sesi 1" sama dengan "sesi 1") di antara yang belum dihapus? (4) Apakah "urutan alami" berarti daftar diurutkan menurut nama dengan angka dibandingkan sebagai bilangan ("Sesi 2" sebelum "Sesi 10"), bukan kolom urutan yang diatur manual? (5) Apakah sesi di master tanpa jam, karena jam ada di jadwal tiap ujian (EXM-06, F1-08.2)? (6) Bagaimana penghapusan sesi atau ruang yang masih dipakai siswa atau jadwal ujian?
- Dampak bila salah: nama sesi dan ruang dipakai di Kartu Login, daftar hadir, dan cetak per ruang (ADM-05); aturan unik yang salah membuat impor siswa (MST-02, MST-05) membuat duplikat atau menolak nilai yang sah. Kapasitas yang dikarang bisa dipakai keliru sebagai batas.
- Opsi yang terlihat: (a) Kedua tabel: `name` dan `capacity`. `name` wajib, dipangkas, 1–64 karakter, unik per tenant tanpa membedakan huruf besar/kecil di antara yang belum dihapus. `capacity` opsional (kosong = tidak ditentukan), bilangan bulat 1–9999, hanya disimpan dan ditampilkan di F1-01.4. Urutan alami menurut nama memakai collation ICU `und-u-kn-true` di PostgreSQL ("Sesi 2" sebelum "Sesi 10"), tanpa kolom urutan manual. Sesi tanpa jam. Soft delete; penolakan untuk yang masih dipakai ditambahkan oleh tugas yang membuat rujukannya (F1-02.1, F1-08.2). (b) Sama dengan (a), tetapi hanya `rooms` yang punya `capacity`. (c) Sama dengan (a), tetapi `capacity` wajib.
- Jawaban: (a) — pemilik produk, 2026-12-18.

## Q-114 · ANSWERED · 2026-12-18
- Tugas: F1-02.1
- Dokumen: PRD MST-01 ("NISN, nama, username, kelas, sesi, ruang, agama, foto, status aktif; tambah, edit, nonaktifkan, hapus"); PRD MST-02 (import memperbarui NISN, nama, kelas, password, agama); PRD MST-05 (sesi/ruang baru bisa diketik di form); PRD AUTH-10 dan 8 (`card_password_enc`); PRD 9 (`/admin/students` CRUD, `master:*`, paginasi `?cursor=&limit=`); PRD 4.6 dan migrasi 0002 (`tenant_settings.religions`); BE §8.6; Q-029 (`inactive` → `invalid_credentials`); TASKLIST F1-02.1
- Pertanyaan: (1) Aturan field: apakah NISN wajib, tepat 10 digit, dan unik per tenant? Berapa panjang maksimum nama? Apakah agama wajib dan harus salah satu dari `tenant_settings.religions`? Apakah kelas wajib, sedangkan sesi dan ruang opsional? (2) Aturan username siswa: karakter yang boleh, panjang, dan apakah keunikan per tenant membedakan huruf besar/kecil (indeks `users_username_key` yang ada saat ini membedakan)? (3) Password Kartu Login saat siswa dibuat lewat form: diketik admin, dibuat server, atau keduanya? Bila dibuat server: panjang dan himpunan karakternya. Apakah password tampil di respons pembuatan, atau hanya lewat pembukaan terenkripsi (`credentials:decrypt`) di tugas cetak kartu? (4) Status aktif: apakah memakai `users.status` (`active`/`inactive`) dan diubah lewat `PATCH`? (5) Hapus: soft delete `students` saja, dan apa yang terjadi pada akun `users` serta username-nya (boleh dipakai lagi atau tidak)? (6) Daftar: urutan, ukuran halaman, pencarian dan filter yang didukung `GET /admin/students`. (7) MST-05 "sesi/ruang baru bisa diketik": apakah API siswa hanya menerima ID, dan sesi/ruang baru dibuat frontend lebih dulu lewat `/admin/session-slots` dan `/admin/rooms`?
- Dampak bila salah: username dan password menentukan login ujian ribuan siswa; aturan yang berbeda dari v1.6 membuat import (F1-02.2) menolak data sah atau membuat duplikat. Password yang tampil di respons atau log melanggar AUTH-10. Username siswa terhapus yang langsung dipakai ulang dapat menyambungkan riwayat ujian ke orang lain.
- Opsi yang terlihat: (a) **Field:** `nisn` opsional, tepat 10 digit, unik per tenant di antara yang belum dihapus; `name` wajib, dipangkas, 1–100 karakter; `religion` opsional, harus sama persis dengan salah satu `tenant_settings.religions` (pengenalan ejaan lain EXM-08 di F1-08); `class_id` wajib, `session_slot_id` dan `room_id` opsional, semuanya harus menunjuk data master tenant yang belum dihapus; kolom foto ditambahkan F1-02.3. **Username:** dipangkas, 3–50 karakter `a–z`, `A–Z`, `0–9`, `.`, `_`, `-`, unik per tenant terhadap semua akun (staf juga) tanpa membedakan huruf besar/kecil. **Password:** opsional di body; bila kosong, server membuat 8 karakter acak dari `A–Z` dan `2–9` tanpa huruf/angka yang mirip (`O`, `I`, `0`, `1`); bila diketik, 6–64 karakter. Disimpan dua kali: hash argon2id di `users.password_hash` untuk login dan `card_password_enc` untuk cetak ulang. Tidak pernah ada di respons atau log; dibuka hanya lewat `credentials:decrypt` di tugas cetak kartu. **Status:** `users.status`, diubah lewat `PATCH { "is_active": false }`; siswa nonaktif tidak bisa login (Q-029) dan sesinya dicabut. **Hapus:** soft delete `students`, akun `users` dijadikan `inactive` dan sesinya dicabut; username tetap terpakai sampai dibersihkan job retensi, agar riwayat tidak tersambung ke orang lain. **Daftar:** urut kelas (`grade_level`, `class_code`) lalu nama; `?cursor=&limit=` dengan `limit` 1–100 (bawaan 25); `q` mencari nama, username, atau NISN; filter `class_id`, `session_slot_id`, `room_id`. **MST-05:** API siswa hanya menerima ID; sesi/ruang baru dibuat frontend lebih dulu. (b) Sama dengan (a), tetapi username yang dihapus boleh langsung dipakai lagi (akun `users` lama diganti nama). (c) Sama dengan (a), tetapi password Kartu Login wajib diketik admin dan tampil sekali di respons pembuatan.
- Jawaban: (a) — pemilik produk, 2026-12-18.

## Q-115 · ANSWERED · 2026-12-18
- Tugas: F1-02.2
- Dokumen: PRD MST-02 (upsert berdasarkan username; NISN, nama, kelas, password, agama diperbarui; tidak menimpa akun berperan lain; laporan baris gagal); PRD 3.4 (batasan dicek ulang saat import); PRD 9 (`POST /admin/students/import`, `master:*`; `Idempotency-Key` wajib pada import; operasi panjang mengembalikan `202` + `job_id` dan progresnya disiarkan lewat WebSocket); PRD 7.3 (katalog event, belum ada event job); PRD 8 (tabel `idempotency_keys`, tanpa kolom); PRD 4.5 (kelebihan kuota tidak memblokir import); BE §3 (`calamine`), §12 (job `import_students`), §14 (kategori objek `imports`; port `ObjectStorage` dibuat F1-04.1); Q-111 (kode kelas sebagai kunci import); Q-114 (aturan field, username, password)
- Pertanyaan: (1) Format file: sheet dan baris header mana, nama kolom apa, kolom mana yang wajib, dan apakah sesi/ruang ikut diimport (MST-02 hanya menyebut NISN, nama, kelas, password, agama)? (2) Arti sel kosong saat memperbarui siswa yang sudah ada (dikosongkan atau tidak diubah), dan password kosong saat membuat siswa baru. (3) Baris yang ditolak: username milik akun berperan lain, milik siswa yang sudah dihapus, atau siswa yang memegang peran staf (SSD dicek ulang); kode alasan per baris apa? (4) Satu transaksi untuk seluruh file, atau per baris (baris sah tetap disimpan, baris gagal dilaporkan)? (5) Batas ukuran file dan jumlah baris. (6) Di mana file disimpan sampai job berjalan: object storage `tenants/{tenant_id}/imports/…` (butuh port `ObjectStorage` dari F1-04.1, yang belum dikerjakan) atau tempat lain? (7) Bentuk `Idempotency-Key`: format kunci, masa simpan, kolom `idempotency_keys`, dan jawaban bila header tidak dikirim. (8) Cara admin melihat hasil: endpoint status/laporan job (tidak ada di PRD 9) dan nama serta bentuk event progres WebSocket (tidak ada di PRD 7.3). (9) Bentuk upload: `multipart/form-data` atau body mentah.
- Dampak bila salah: import menimpa akun staf atau memberi siswa peran yang melanggar SSD; import ulang membuat data ganda; file besar menghabiskan memori API; admin tidak tahu baris mana yang gagal; format kolom yang berbeda dari v1.6 membuat file sekolah lama tidak bisa dipakai.
- Opsi yang terlihat: (a) **Format:** `.xlsx` saja (magic bytes ZIP + dibaca `calamine`), sheet pertama, baris 1 header; kolom dikenali dari nama header tanpa membedakan huruf besar/kecil dan urutan bebas: `username`, `nama`, `kelas` (wajib), `nisn`, `agama`, `sesi`, `ruang`, `password` (opsional); header tak dikenal diabaikan; `kelas` dicocokkan dengan kode kelas setelah normalisasi Q-111, `sesi`/`ruang` dengan nama tanpa membedakan huruf besar/kecil (tidak dibuat otomatis); nilai divalidasi dengan aturan Q-114. **Sel kosong:** saat memperbarui berarti tidak diubah (termasuk password); saat membuat, password kosong dibuat server seperti Q-114. **Penolakan per baris** dengan `{row, field, code}`: `role_conflict` (username milik akun non-siswa), `taken` (username milik siswa terhapus), `constraint_violation` dengan `constraint: ssd_student_staff` (siswa memegang peran staf), `duplicate_in_file` (username sama muncul lagi di file), serta kode validasi Q-114 (`required`, `invalid`). **Transaksi per baris:** baris sah disimpan, baris gagal dilaporkan; status siswa yang sudah ada tidak diubah import. **Batas:** 5 MB dan 5.000 baris data; melebihi → `422 validation_failed` (`file`, `too_large`). **Penyimpanan:** file disimpan di object storage `tenants/{tenant_id}/imports/{uuid}.xlsx` lalu dihapus setelah job selesai, sehingga F1-02.2 bergantung pada F1-04.1 (F1-04.1 dikerjakan lebih dulu). **Idempotency-Key:** header wajib, UUID; tabel `idempotency_keys(tenant_id, key, user_id, route, request_hash, response jsonb, created_at)` disimpan 24 jam; kunci sama + isi sama → jawaban `202` yang sama (`job_id` sama); isi berbeda → `409 idempotency_conflict`; tanpa header → `422 validation_failed` (`Idempotency-Key`, `required`). **Hasil:** `POST` → `202 {"job_id"}`; `GET /admin/jobs/{id}` (`master:view`, hanya job tenant sendiri) → `{status, kind, total, processed, created, updated, failed, errors: [{row, field, code}]}`; event `job_progress` di kanal `t:{tid}:user:{uid}` pembuat job dengan `{job_id, kind, status, processed, total}`, digabung maksimal 1 per detik. **Upload:** `multipart/form-data` field `file`. (b) Sama dengan (a), tetapi file disimpan sementara di PostgreSQL (tabel `import_files`, `bytea`) agar tidak menunggu F1-04.1; menyimpang dari BE §14 sehingga perlu ADR. (c) Sama dengan (a), tetapi satu transaksi untuk seluruh file: satu baris gagal membatalkan semuanya dan laporan berisi semua baris gagal.
- Jawaban: (a) — pemilik produk, 2026-12-18. F1-04.1 dikerjakan lebih dulu.

## Q-116 · ANSWERED · 2026-12-18
- Tugas: F1-04.1
- Dokumen: PRD QB-04 (tempel gambar langsung terunggah), QB-06 (media sampai 100 MB: audio mp3/wav/m4a/ogg/aac/flac, video mp4/webm/mov; SVG dan berkas berisi HTML/skrip ditolak); PRD 8 (`media_assets.storage_key` berprefix tenant, kolom lain tidak disebut); PRD 9 (`POST /admin/media`, hak `questions:*`); BE §7.2 (tidak ada kode galat untuk berkas terlalu besar atau jenis tidak diizinkan; kode baru hanya lewat perubahan dokumen); BE §14 (kunci objek `tenants/{tenant_id}/media/{uuid}.{ext}`; unduh lewat URL bertanda tangan `GET /api/v1/media/{media_id}`); ADR-0003 (baris `media` dibuat setelah upload berhasil; pembersihan objek yatim "ditentukan di tugas media"); katalog izin (`questions:create`, `questions:update` terpisah, berpola cakupan paket soal)
- Pertanyaan: (1) Izin mana untuk `POST /admin/media`: `questions:create`, `questions:update`, atau keduanya diterima? (2) Jenis file apa yang diterima selain audio/video QB-06: gambar untuk QB-04 (PNG, JPEG, GIF, WebP)? Apakah batas 100 MB berlaku untuk semua jenis? (3) Kolom `media_assets` dan isi respons upload; apakah respons memuat URL unduh bertanda tangan (rute `GET /api/v1/media/{id}` tidak ada di tugas ini)? (4) Kode galat untuk berkas terlalu besar dan jenis tidak diizinkan. (5) Cara membersihkan objek yatim (objek tersimpan tetapi barisnya gagal dibuat).
- Dampak bila salah: izin yang salah membuat Guru tidak bisa menempel gambar atau membuat peran lain bisa mengunggah; jenis file yang terlalu longgar membuka SEC-006; kolom yang kurang memaksa migrasi expand–contract saat bank soal (F1-06) dan unduhan media dibangun; objek yatim menghabiskan disk yang direplikasi penuh di kedua node.
- Opsi yang terlihat: (a) **Izin:** `questions:update` (upload media bagian dari menyunting isi soal; semua peran yang punya `questions:create` juga punya `questions:update`), diperiksa pada cakupan tenant karena media belum terikat paket. **Jenis:** ditentukan dari magic bytes (`infer`), bukan nama file atau header: gambar `png`, `jpg`, `gif`, `webp`; audio `mp3`, `wav`, `m4a`, `ogg`, `aac`, `flac`; video `mp4`, `webm`, `mov`; selain itu ditolak, termasuk SVG/HTML/XML/skrip; batas 100 MB untuk semua jenis, dihitung saat streaming tanpa membaca penuh ke memori. **Kolom:** `media_assets(tenant_id, id, kind ('image'|'audio'|'video'), content_type, ext, size_bytes, storage_key, original_name (dipangkas, maks. 255 karakter, hanya untuk tampilan), created_by, created_at, deleted_at)`, RLS, `storage_key` = `tenants/{tenant_id}/media/{id}.{ext}`. **Respons:** `201 {id, kind, content_type, size_bytes, original_name, created_at}` tanpa URL; URL bertanda tangan ditambahkan oleh tugas yang membangun rute unduh media. **Galat:** `422 validation_failed` dengan field `file` dan kode `required` (tidak ada berkas), `too_large` (> 100 MB), `type_not_allowed` (jenis tidak diizinkan), sehingga tidak perlu kode BE §7.2 baru. **Upload:** `multipart/form-data`, satu field `file`. **Objek yatim:** bila menulis baris gagal setelah objek tersimpan, objek dihapus saat itu juga (upaya terbaik, galatnya dicatat); upload multipart yang gagal di tengah diakhiri `AbortMultipartUpload` (ADR-0003); penyapu berkala untuk sisa yang lolos menjadi tugas lanjutan terpisah. (b) Sama dengan (a), tetapi izin `questions:create`. (c) Sama dengan (a), tetapi respons langsung memuat URL bertanda tangan 60 menit, sehingga rute `GET /api/v1/media/{media_id}` ikut dibangun di F1-04.1.
- Jawaban: (a) — pemilik produk, 2026-12-18.

## Q-117 · ANSWERED · 2026-12-18
- Tugas: F1-04.1
- Dokumen: Q-116 (a) (izin `questions:update` diperiksa pada cakupan tenant karena media belum terikat paket); `policies/schema.cedarschema` (`questions:create` dan `questions:update` hanya `appliesTo` sumber daya `QuestionPackage`; `exams:create` `appliesTo` `Tenant`); katalog izin (`questions:*` berjenis sumber daya `QuestionPackage`); BE §9.9 dan Q-079 (gerbang rute hanya memeriksa izin pada cakupan apa pun; ABAC, termasuk ABAC-03 tenant ditangguhkan dan ABAC-04 impersonasi, diputuskan use case lewat `Authorizer`); PRD 3.5
- Pertanyaan: Q-116 (a) tidak dapat dijalankan apa adanya: `Authorizer` menolak `questions:update` untuk sumber daya `Tenant` karena jenis sumber dayanya tidak sesuai skema, sedangkan saat upload belum ada paket soal yang dapat dijadikan sumber daya. Bagaimana upload media diotorisasi?
- Dampak bila salah: hanya mengandalkan gerbang rute melewatkan ABAC-03 (penulisan saat tenant ditangguhkan) dan ABAC-04; mengubah jenis sumber daya `questions:update` memengaruhi ABAC-02 (kepemilikan paket) di F1-05.1 dan F1-06.
- Opsi yang terlihat: (a) Upload media memakai izin `questions:create`, dan `questions:create` di katalog serta skema Cedar diubah menjadi berlaku pada sumber daya `Tenant` (seperti `exams:create`, karena yang dibuat belum ada); tetap termasuk grup `tenant_writes` sehingga ABAC-03/04 berlaku; pembuatan paket di F1-05.1 memakai pola yang sama. Grant bercakupan mata pelajaran tidak cukup untuk upload (sama dengan `exams:create`). (b) Tetap `questions:update`, dan katalog serta skema Cedar diubah agar `questions:update` berlaku pada `QuestionPackage` dan `Tenant`; kebijakan ABAC-02 hanya menilai `QuestionPackage`. (c) Upload media selalu dalam konteks paket (`POST /admin/media` dengan `package_id`, diotorisasi `questions:update` pada paket itu, termasuk ABAC-02); rute media dipindah ke tugas baru setelah F1-05.1, sedangkan F1-04.1 hanya berisi port `ObjectStorage`, adapter S3, dan tabel `media_assets`, sehingga F1-02.2 tidak menunggu F1-05.1.
- Jawaban: (a) — pemilik produk, 2026-12-18.

## Q-118 · ANSWERED · 2026-12-19
- Tugas: F1-02.2
- Dokumen: Q-115 (a) (`POST /admin/students/import` → `202 {"job_id"}`; `GET /admin/jobs/{id}` → `{status, kind, total, processed, created, updated, failed, errors}`; job dikerjakan per baris); BE §5.1 (`ezcbt_app`: DML tabel tenant; `ezcbt_worker`: DML hanya `jobs` dan `job_schedules`), BE §5.4 baris "Tabel tanpa `tenant_id` sebagai batas isolasi … `jobs` … diakses lewat `ezcbt_worker`", BE §4 (`DATABASE_WORKER_QUEUE_URL` hanya untuk worker), BE §12 (kolom `jobs` tanpa progres atau hasil; `max_attempts` dengan retry backoff); migrasi 0004 (`jobs` tanpa RLS, hanya `GRANT … TO ezcbt_worker`)
- Pertanyaan: (1) Bagaimana `ezcbt-api` membuat job `import_students`, padahal `jobs` hanya dapat ditulis `ezcbt_worker` dan API tidak memegang `DATABASE_WORKER_QUEUE_URL`? (2) Di mana `total`, `processed`, `created`, `updated`, `failed`, `errors` disimpan agar dapat dibaca `GET /admin/jobs/{id}` dengan isolasi tenant, padahal `jobs` tidak punya kolom itu dan tidak ber-RLS? (3) Apakah job import diulang otomatis bila gagal di tengah (retry BE §12), padahal baris yang sudah tersimpan per transaksi akan dihitung ulang sebagai `updated`?
- Dampak bila salah: memberi `ezcbt_app` akses langsung ke `jobs` membuka job tenant lain (tabel tanpa RLS); menyimpan laporan hanya di Dragonfly membuat laporan hilang; retry otomatis membuat laporan import menyesatkan.
- Opsi yang terlihat: (a) Fungsi `SECURITY DEFINER` `enqueue_tenant_job(id, kind, payload)` milik `ezcbt_owner`, `EXECUTE` hanya untuk `ezcbt_app`: menyisipkan ke `jobs` dengan `tenant_id = app.tenant_id` sesi (kosong → galat) dan hanya untuk `kind` on-demand tenant yang terdaftar (`import_students` sekarang); `ezcbt_app` tetap tanpa hak langsung atas `jobs`. Progres dan hasil disimpan di tabel tenant baru `job_runs(tenant_id, id = jobs.id, kind, created_by, status ('queued'|'running'|'succeeded'|'failed'), total, processed, created, updated, failed, errors jsonb, created_at, updated_at)` dengan RLS: dibuat API dalam transaksi yang sama dengan kunci idempoten dan pemanggilan fungsi, diperbarui worker lewat `TenantTx` (`ezcbt_app`), dan dibaca `GET /admin/jobs/{id}`. `errors` dibatasi 5.000 entri (sama dengan batas baris). `import_students` dibuat dengan `max_attempts = 1`: tidak diulang otomatis; bila gagal, `job_runs.status = failed` dengan hasil sejauh itu, file dihapus, dan admin mengunggah ulang. (b) API juga memegang pool `ezcbt_worker` (`DATABASE_WORKER_QUEUE_URL` wajib untuk API), dan kolom progres/hasil ditambahkan ke `jobs`; `GET /admin/jobs/{id}` membaca `jobs` dengan saringan `tenant_id` di aplikasi. Mengubah BE §4, §5.1, dan §12 sehingga perlu ADR. (c) Sama dengan (a) untuk pembuatan job dan `max_attempts`, tetapi progres dan hasil hanya di Dragonfly (`t:{tid}:job:{id}`, kedaluwarsa 24 jam), tanpa tabel baru.
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-119 · ANSWERED · 2026-12-19
- Tugas: F1-02.2
- Dokumen: Q-115 (a) (`idempotency_keys.request_hash`; kunci sama + isi sama → jawaban sama, isi berbeda → `409 idempotency_conflict`); BE §3 ("Dependensi di luar tabel ini memerlukan ADR"; tidak ada crate hash kriptografis); BE §14 (URL media HMAC-SHA256 untuk F1-04.2, juga tanpa crate); AGENT.md §8; ADR-0004 (preseden ADR dependensi kecil)
- Pertanyaan: Dengan apa `request_hash` dihitung? Tabel BE §3 tidak memuat crate hash, dan hash bawaan Rust (`DefaultHasher`) tidak dijamin sama antarversi Rust, sehingga kunci yang tersimpan bisa salah dinilai "isi berbeda" setelah deploy.
- Dampak bila salah: hash yang tidak stabil membuat import ulang yang sah ditolak `idempotency_conflict`; hash yang lemah membuat isi berbeda dianggap sama sehingga file kedua tidak diimport.
- Opsi yang terlihat: (a) ADR baru (Proposed oleh agen, diterima pemilik produk) menambah `sha2` ke BE §3 untuk `request_hash` = SHA-256 atas rute dan isi berkas; sekaligus `hmac` untuk URL bertanda tangan BE §14 (F1-04.2). Keduanya RustCrypto (MIT/Apache-2.0) dan sudah ada di `Cargo.lock` sebagai dependensi transitif `aws-sdk-s3`, sehingga tidak menambah crate ke build. (b) Tanpa crate baru: `request_hash` = ukuran berkas + ETag objek yang dikembalikan object storage. ETag bergantung pada cara upload (satu bagian atau multipart), sehingga hanya andal untuk berkas ≤ 8 MiB (batas import 5 MB). (c) `request_hash` tidak dipakai: kunci sama selalu mengembalikan jawaban pertama tanpa membandingkan isi (menyimpang dari Q-115 (a): tidak ada `409 idempotency_conflict`).
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-120 · ANSWERED · 2026-12-19
- Tugas: F1-02.2
- Dokumen: PRD 9 tabel endpoint (baris "Jobs | `GET /jobs/:id` | Pemilik job"); Q-115 (a) (`GET /admin/jobs/{id}` dengan `master:view`, "hanya job tenant sendiri"; butir Dokumen Q-115 keliru menyebut endpoint job "tidak ada di PRD 9"); Q-118 (a) (`job_runs.created_by`); AGENT.md §1.1 (PRD di atas jawaban pertanyaan), §1.2
- Pertanyaan: Rute dan aturan akses status job mana yang berlaku? PRD 9 menetapkan `GET /jobs/:id` untuk pemilik job (pembuatnya), sedangkan Q-115 (a) menetapkan `GET /admin/jobs/{id}` untuk siapa pun yang memegang `master:view` di tenant yang sama.
- Dampak bila salah: dengan aturan Q-115, admin lain yang memegang `master:view` dapat membaca laporan import (username dan nomor baris yang gagal) milik admin lain; dengan aturan PRD, admin lain tidak dapat melihat job yang dibuat rekannya. Path yang berbeda dari PRD membuat klien dan dokumentasi API tidak sejalan.
- Opsi yang terlihat: (a) Ikuti PRD 9: `GET /api/v1/jobs/{id}`, cukup login (`.authenticated()`), hanya pembuat job (`job_runs.created_by` = pengguna sesi, di tenant yang sama) yang dapat membacanya; job milik orang lain atau tenant lain → `404 not_found`. Bentuk jawaban tetap Q-115 (a). Job jenis lain nanti (import soal, foto) memakai rute yang sama. (b) Ikuti Q-115 (a): `GET /api/v1/admin/jobs/{id}` dengan `master:view`; PRD 9 perlu diubah oleh pemilik produk. (c) Path PRD `GET /api/v1/jobs/{id}`; pembuat job selalu boleh, dan pengguna lain di tenant yang sama boleh bila memegang `master:view`.
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-121 · ANSWERED · 2026-12-19
- Tugas: F1-02.3
- Dokumen: PRD MST-03 ("nama file acak, batas ukuran per foto, perlindungan zip bomb, pesan galat yang menjelaskan penyebab"), PRD 8 (`students.photo_asset_id`), PRD 9 (`POST /admin/students/photos` (ZIP), `master:*`); BE §12 (job `import_photos_zip`, on-demand), BE §14 (kategori kunci `photos`; "foto per file sesuai konfigurasi, ZIP foto dengan batas rasio dekompresi"; `infer`); BE §4 (tidak ada variabel batas foto); migrasi 0016 (`students` tanpa kolom foto), 0017 (`media_assets.storage_key` hanya kategori `media`); Q-115 (a), Q-118 (a), Q-120 (a) (pola import, `job_runs`, `GET /jobs/{id}`)
- Pertanyaan: (1) Bagaimana berkas di dalam ZIP dicocokkan dengan siswa (username, NISN, atau keduanya; folder; huruf besar/kecil; entri ganda)? (2) Jenis gambar apa yang diterima? (3) Berapa batas ukuran per foto (nama variabel dan bawaannya), batas ukuran ZIP, jumlah entri, dan batas rasio dekompresi? (4) Di mana foto disimpan dan dirujuk (`photo_asset_id` ke tabel apa; kategori kunci `photos` sementara `media_assets` hanya mengizinkan `media`), dan apa yang terjadi pada foto lama? (5) Kode galat apa untuk penolakan seluruh ZIP dan untuk tiap entri, dan bagaimana bentuk laporannya? (6) Apakah alurnya sama dengan import siswa (Idempotency-Key, `202 {job_id}`, `job_runs`, `GET /jobs/{id}`, `max_attempts = 1`)?
- Dampak bila salah: pencocokan yang keliru memasang foto ke siswa lain (data pribadi tertukar, terlihat di halaman ujian STU-03); batas yang terlalu longgar membuat worker kehabisan memori atau disk (zip bomb); kode galat yang dikarang membuat pesan galat frontend tidak sejalan dengan BE §7.2; model penyimpanan yang berbeda dari PRD 8 perlu migrasi ulang.
- Opsi yang terlihat: (a) **Pencocokan:** nama berkas tanpa ekstensi (folder di dalam ZIP diabaikan) dicocokkan dengan `username` siswa yang belum dihapus tanpa membedakan huruf besar/kecil; bila tidak ada, dengan `nisn`. Entri folder, `__MACOSX/`, dan berkas berawalan `.` dilewati. Dua entri untuk siswa yang sama → keduanya `duplicate_in_file`. **Jenis:** jpg, png, webp menurut magic bytes (`infer`); lainnya `type_not_allowed`. **Batas:** `PHOTO_MAX_BYTES` bawaan 2 MB per foto (ukuran setelah dekompresi, dihitung saat membaca, bukan dari header ZIP); ZIP maks. 100 MB dan 5.000 entri; rasio dekompresi (ukuran asli ÷ ukuran terkompresi) per entri dan total maks. 100. **Pemeriksaan sinkron saat upload** (direktori pusat ZIP dibaca tanpa mendekompresi): bukan ZIP → `422 validation_failed` (`file`, `type_not_allowed`); melewati ukuran atau jumlah entri → (`file`, `too_large`); melewati rasio → (`file`, `compression_ratio`), kode field baru. **Penyimpanan:** kolom baru `students.photo_asset_id` → `media_assets` (`kind = image`), dengan kolom baru `media_assets.category` (`media` | `photos`) sehingga objek foto berada di `tenants/{tenant_id}/photos/{uuid}.{ext}` (nama acak; nama asal hanya untuk tampilan); foto lama di-soft-delete (`deleted_at`) dan objeknya dihapus job retensi. **Laporan:** `job_runs.errors` berisi `{row: nomor entri, field: nama berkas di ZIP (maks. 255 karakter), code}` dengan kode `not_found` (tidak ada siswa), `duplicate_in_file`, `type_not_allowed`, `too_large`; `updated` = foto terpasang. **Alur:** sama dengan import siswa: `POST /api/v1/admin/students/photos` (`master:manage`, multipart `file`, Idempotency-Key wajib) → `202 {"job_id"}`, `enqueue_tenant_job` menerima `import_photos_zip` dengan `max_attempts = 1`, status lewat `GET /api/v1/jobs/{id}`. Pemeriksaan rasio yang sama juga dipakai untuk berkas `.xlsx` import siswa sebelum dibaca (menutup risiko sisa F1-02.2). URL tampilan foto (signed URL) dikerjakan F1-04.2. (b) Seperti (a) tetapi pencocokan hanya dengan `username`. (c) Angka atau model penyimpanan lain dari pemilik produk (mis. tabel `student_photos` terpisah).
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-122 · ANSWERED · 2026-12-19
- Tugas: F1-02.3
- Dokumen: BE §3 ("Dependensi di luar tabel ini memerlukan ADR"; tabel tidak memuat crate ZIP); BE §14 (ZIP foto dengan batas rasio dekompresi); `Cargo.lock` (`zip` 9.x sudah ada secara transitif lewat `calamine`)
- Pertanyaan: Dengan crate apa ZIP foto dibaca? Membaca direktori pusat dan mendekompresi entri dengan batas ukuran butuh pustaka ZIP, yang tidak ada di BE §3.
- Dampak bila salah: parser ZIP buatan sendiri rawan celah (zip bomb, path traversal, entri bertumpuk); pustaka yang belum diaudit menambah risiko rantai pasok.
- Opsi yang terlihat: (a) ADR baru (Proposed oleh agen, diterima pemilik produk) menambah `zip` ke BE §3 (hanya membaca, fitur `deflate`), versi yang sama dengan yang sudah dipakai `calamine` sehingga tidak menambah crate baru di `Cargo.lock`. (b) `async_zip` (membaca langsung dari stream async). (c) Parser ZIP buatan sendiri.
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-123 · ANSWERED · 2026-12-19
- Tugas: F1-04.2
- Dokumen: BE §14 (URL HMAC-SHA256 atas `tenant_id`, `media_id`, `exp`; host request = tenant pemilik; range request; header respons; masa berlaku staf 60 menit; "URL diterbitkan di DTO yang memuat konten"); BE §7.2 (tidak ada kode untuk tanda tangan salah atau kedaluwarsa; "Kode baru hanya lewat perubahan dokumen ini"); BE §4 (`MEDIA_URL_SECRET`); Q-114 (a) ("URL bertanda tangan ditambahkan oleh tugas yang membangun rute unduh media"); Q-121 (a) (URL tampilan foto dikerjakan F1-04.2); ADR-0011 (`hmac`)
- Pertanyaan: (1) Jawaban apa untuk parameter hilang, tanda tangan salah, kedaluwarsa, tanda tangan tenant lain, dan media yang tidak ada atau sudah dihapus? (2) Bagaimana bentuk `exp` dan `sig`, dan apa tepatnya yang ditandatangani? (3) Bagaimana header `Range` yang tidak bisa diurai, berisi beberapa rentang, atau di luar ukuran berkas dilayani? (4) DTO mana yang di tugas ini mulai memuat URL?
- Dampak bila salah: jawaban galat yang berbeda per kasus membocorkan keberadaan media tenant lain; range yang keliru membuat audio dan video tidak bisa digeser (seek) di Safari/iOS; tanpa URL di DTO mana pun, rute ini belum bisa dipakai frontend (foto siswa F1-02.3 tetap tidak tampil); kode galat yang dikarang menyimpang dari BE §7.2.
- Opsi yang terlihat: (a) **Galat:** semua kasus (parameter hilang atau tidak sah, tanda tangan salah, kedaluwarsa, tanda tangan untuk tenant atau media lain, media tidak ada atau sudah dihapus, host bukan tenant) → `404 not_found` yang sama, tanpa kode BE §7.2 baru. **Format:** `exp` = detik Unix; `sig` = HMAC-SHA256(`MEDIA_URL_SECRET`, `"{tenant_id}.{media_id}.{exp}"`) dalam base64url tanpa padding, dibandingkan waktu-konstan; URL relatif `/api/v1/media/{media_id}?exp=…&sig=…` (host sama dengan frontend). **Range:** satu rentang (`bytes=a-b`, `bytes=a-`, `bytes=-n`) → `206` + `Content-Range`; header yang tidak bisa diurai atau berisi lebih dari satu rentang diabaikan → `200` utuh; rentang di luar ukuran → `416` dengan `Content-Range: bytes */{ukuran}` tanpa badan; setiap respons media membawa `Accept-Ranges: bytes`, `Content-Type` dari `media_assets`, `Content-Length`, dan header BE §14. **DTO:** respons `POST /admin/media` (201) menambah `url` dan `url_expires_at` (60 menit); `GET /admin/students` dan `GET /admin/students/{id}` menambah `photo_url` (null bila tanpa foto, 60 menit). Paper siswa (tenggat + 60 menit), detail soal, dan wacana menerbitkan URL di tugasnya masing-masing. (b) Seperti (a), tetapi tanda tangan salah atau kedaluwarsa → `403 forbidden`, sedangkan media tidak ada → `404 not_found`. (c) Seperti (a), tetapi DTO siswa tidak diubah di tugas ini (hanya respons upload media).
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-124 · ANSWERED · 2026-12-19
- Tugas: F1-04.2
- Dokumen: BE §3 ("Dependensi di luar tabel ini memerlukan ADR"; tabel tidak memuat crate aliran/stream); BE §14 (media sampai 100 MB, unduh dengan range request untuk `<audio>`/`<video>`); ADR-0003 (unduhan streaming dengan range request); `crates/api` hanya bergantung pada `axum`, yang menerima body streaming lewat `Body::from_stream` (trait `futures_core::Stream`) atau `Body::new` (trait `http_body::Body`, tanpa ekspor `Frame`)
- Pertanyaan: Dengan crate apa rute unduh mengalirkan isi objek dari object storage ke respons HTTP? Tanpa crate trait aliran, `crates/api` hanya bisa memuat seluruh berkas ke memori sebelum mengirimnya.
- Dampak bila salah: memuat berkas utuh berarti setiap pemutaran video 100 MB menahan 100 MB memori API (browser meminta `bytes=0-` saat mulai memutar), sehingga beberapa siswa yang memutar media bersamaan bisa menghabiskan memori server; crate tambahan yang tidak diperlukan menambah risiko rantai pasok.
- Opsi yang terlihat: (a) ADR baru (Proposed oleh agen, diterima pemilik produk) menambah `futures-core` 0.3 (hanya trait `Stream`, tanpa dependensi lain) ke BE §3; adaptor kecil di `crates/api` mengubah `ByteSource` port storage menjadi `Stream`; versinya sama dengan yang sudah dipakai `axum`, sehingga tidak menambah crate baru di `Cargo.lock`. (b) Seperti (a) tetapi `futures-util` 0.3 (memakai `stream::unfold`, tanpa adaptor buatan sendiri; crate lebih besar). (c) Seperti (a) tetapi `http-body` 1 (mengimplementasikan `http_body::Body` langsung). (d) Tanpa crate baru: isi objek dimuat utuh ke memori sebelum dikirim.
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-125 · ANSWERED · 2026-12-19
- Tugas: F1-05.1
- Dokumen: PRD QB-01 (kode otomatis `MAPEL-TINGKAT-JENIS-NNN`, misalnya `BING-X-PSAT-001`, dan kolom nama guru pembuat); PRD QB-02 (Guru hanya melihat paket miliknya; Admin dan Operator melihat semua); PRD QB-15 (berbagi ke guru lain dalam tenant, "lihat atau salin"); PRD ABAC-02 ("Guru hanya mengubah paket soal ... miliknya atau yang dibagikan kepadanya"); PRD 8 (`question_packages` tanpa rincian kolom; tidak ada tabel berbagi); PRD 9 (hanya `/admin/question-packages` (CRUD), `questions:*`); `policies/abac/02-ownership.cedar` (`resource.owner == principal || resource.shared_with.contains(principal)`); ADR-0009 (cabang kurikulum tidak dibatasi ABAC-02); Q-112 (a) (kode mapel/jenis ujian `A–Z0–9` 1–10 karakter, boleh diubah tanpa mengubah kode paket yang sudah terbentuk; penolakan hapus mapel/jenis ujian yang dipakai ditambahkan F1-05.1); Q-117 (a) (`questions:create` pada sumber daya `Tenant`, juga untuk pembuatan paket); `classes.grade_level` smallint 1–12; tabel `users` tidak punya kolom nama, dan `staff_profiles` (F1-03.1) masih BLOCKED oleh Q-109
- Pertanyaan: (1) Kolom `question_packages` selain kode: apa saja, mana yang wajib, dan mana yang boleh diubah? (2) Bagian TINGKAT ditulis bagaimana (contoh `X` untuk kelas 10)? NNN dihitung per apa, berapa digit, apakah nomor paket yang dihapus dipakai ulang, dan apakah kode berubah bila mapel/tingkat/jenis paket diubah? (3) "Nama guru pembuat" diambil dari mana, karena `users` tidak punya nama dan `staff_profiles` belum ada? (4) Berbagi: disimpan di mana, mode apa saja, siapa penerimanya, lewat endpoint apa, dan apakah penerima boleh mengubah paket (ABAC-02 dan kebijakan Cedar mengizinkan `shared_with` mengubah, sedangkan QB-15 hanya menyebut lihat atau salin)? (5) "Salin" menghasilkan apa, lewat endpoint apa, dan bagaimana soal ikut tersalin padahal soal baru dibuat di F1-05.2? (6) Siapa yang melihat semua paket: tepat Admin dan Operator (QB-02), atau semua yang izinnya dari cabang kurikulum (Koordinator Kurikulum ke atas, sama dengan pengecualian ABAC-02)? Apa jawaban untuk paket yang tidak boleh dilihat? (7) Galat apa untuk menghapus mapel atau jenis ujian yang masih dipakai paket?
- Dampak bila salah: kode paket tercetak di kop ekspor (RES-07) dan dipakai sekolah sebagai rujukan, sehingga mengubah pola atau penomoran setelah paket dibuat butuh migrasi data; aturan lihat/ubah yang salah membuka bank soal guru lain (kebocoran soal ujian) atau mengunci guru dari paket yang dibagikan kepadanya; endpoint berbagi dan salin yang dikarang menambah kontrak API di luar PRD 9.
- Opsi yang terlihat: (a) **Kolom:** `name` (wajib, dipangkas, 1–200 karakter, tidak harus unik), `subject_id`, `grade_level` (1–12, diperiksa terhadap jenjang tenant seperti `classes`), `exam_type_id` (ketiganya wajib, FK komposit), `owner_id` (pembuat, FK komposit ke `users`), `created_at`, `updated_at`, `deleted_at`; setelah dibuat hanya `name` yang boleh diubah, sehingga kode selalu sesuai mapel, tingkat, dan jenisnya. **Kode:** `{kode mapel}-{tingkat angka Romawi I–XII}-{kode jenis ujian}-{NNN}`; NNN per tenant per awalan (mapel, tingkat, jenis), mulai 001, minimal 3 digit (lebih dari 999 menjadi 4 digit), tidak pernah dipakai ulang walau paket dihapus; diambil dari tabel penghitung `question_package_counters(tenant_id, prefix, last_number)` lewat `INSERT ... ON CONFLICT DO UPDATE ... RETURNING` dalam transaksi pembuatan paket, sehingga dua pembuatan bersamaan tidak mendapat nomor sama; kode unik per tenant (termasuk paket terhapus) dan tidak berubah walau kode mapel/jenis ujian diubah kemudian (Q-112). **Nama pembuat:** respons memuat `owner_id` dan `owner_username` (dari `users.username`); `owner_name` ditambahkan oleh F1-03.1 setelah `staff_profiles` ada. **Berbagi:** tabel `question_package_shares(tenant_id, package_id, user_id, mode ('view' \| 'copy'), created_by, created_at)` dengan PK `(tenant_id, package_id, user_id)` dan RLS; penerima adalah pengguna aktif berperan `guru` di tenant yang sama, bukan pemilik; `PUT /admin/question-packages/{id}/shares` dengan `{shares: [{user_id, mode}]}` mengganti seluruh daftar (diotorisasi `questions:update` pada paket, jadi hanya pemilik atau cabang kurikulum); `copy` mencakup `view`; berbagi **tidak** memberi hak mengubah: atribut Cedar `shared_with` diisi kosong sehingga ABAC-02 hanya meloloskan pemilik dan cabang kurikulum (perubahan teks PRD ABAC-02 bila perlu lewat ADR terpisah). **Salin:** `POST /admin/question-packages/{id}/copy` (diotorisasi `questions:create` pada `Tenant`; paket harus terlihat dan, untuk Guru yang bukan pemilik, dibagikan dengan mode `copy`) membuat paket baru milik penyalin dengan mapel, tingkat, jenis, dan nama yang sama serta kode baru; di F1-05.1 hanya data paket yang tersalin, lalu F1-05.2 dan F1-05.3 memperluas salin ke soal dan wacana. **Lihat:** semua paket terlihat bila grant `questions:view` pelaku berasal dari cabang kurikulum (Koordinator Kurikulum, Operator, Admin Sekolah), konsisten dengan ABAC-02; selain itu hanya paket miliknya atau yang dibagikan kepadanya; paket yang tidak terlihat dijawab `404 not_found`. **Rute:** `GET /admin/question-packages` (cursor + `limit`, pencarian `q` pada kode dan nama, urut menurut kode), `POST` (201), `GET /{id}`, `PATCH /{id}` (`name`), `DELETE /{id}` (soft delete, 204), ditambah `shares` dan `copy` di atas; audit `question_package.created/updated/deleted/shared/copied`. **Hapus master:** menghapus mapel atau jenis ujian yang dipakai paket yang belum dihapus ditolak `422 validation_failed` dengan galat field `id` berkode `in_use`. (b) Sama dengan (a), tetapi berbagi memberi hak mengubah sesuai teks ABAC-02: `shared_with` berisi semua penerima berbagi (kedua mode), sehingga penerima boleh menyunting paket dan soalnya, sedangkan hapus dan atur berbagi tetap hanya pemilik dan cabang kurikulum. (c) Sama dengan (a), tetapi mapel, tingkat, dan jenis boleh diubah setelah paket dibuat; kode paket tidak ikut berubah.
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-126 · ANSWERED · 2026-12-19
- Tugas: F1-05.2
- Dokumen: PRD QB-03 (enam tipe: Pilihan Ganda, PG Kompleks, Benar/Salah, Benar/Salah Majemuk, Menjodohkan, Uraian); PRD QB-07 (PG, PG Kompleks, dan Benar/Salah tanpa kunci ditolak dengan menyebut nomor soal; opsi kembar ditolak); PRD QB-12 (paket terkunci setelah ada peserta; urutan soal stabil setelah disunting); PRD 8 (`questions.type` 6 tipe, `content` Markdown, `sort_order` stabil, tabel `question_options`, `question_pairs`, `question_statements` tanpa rincian kolom; `question_options.is_correct` tidak pernah ke siswa); PRD 9 (hanya `/admin/question-packages/:id/questions`, `questions:*`); BE §7.2 (`missing_answer_key` 422 dengan `details.numbers`, `duplicate_options` 422, `package_locked` 409); BE §14 (konten soal menyimpan rujukan `media_id`, bukan URL mentah; URL bertanda tangan diterbitkan di DTO detail soal, berlaku 60 menit untuk staf); PRD RES-03 dan BE LOGIC-004 (skor esai divalidasi terhadap bobot soal); BE §12 (aturan skor diporting dari v1.6 lewat ADR-0006, belum ada); Q-125 (a) (paket: Guru hanya melihat miliknya atau yang dibagikan, berbagi tidak memberi hak ubah, salin di F1-05.1 hanya data paket); wacana (`passages`) adalah F1-05.3; tabel `exam_participants` belum ada
- Pertanyaan: (1) Kolom `questions` selain `type`, `content`, dan `sort_order`: apakah ada bobot, pembahasan/rubrik, dan berapa batas panjang konten? Nama nilai `type` apa? (2) Struktur per tipe: Benar/Salah disimpan bagaimana; berapa batas jumlah opsi, pasangan, dan pernyataan; berapa opsi benar yang sah untuk PG dan PG Kompleks? (3) Apa yang dihitung "kembar" (opsi, juga sisi pasangan menjodohkan?) dan isi `details` untuk `duplicate_options`? (4) "Nomor soal" di `missing_answer_key` dihitung bagaimana, dan bagaimana `sort_order` dibuat agar stabil (apakah ada endpoint ubah urutan)? (5) Rute dan izin turunan `/admin/question-packages/{id}/questions` (daftar, detail, ubah, hapus), siapa yang boleh mengubah soal di paket orang lain, dan apakah daftar dipaginasi? (6) Saat soal disunting, apakah ID opsi dipertahankan (jawaban siswa merujuk ID opsi), dan apakah `package_locked` diterapkan sekarang padahal `exam_participants` belum ada? (7) Format rujukan media di Markdown dan apakah respons menerbitkan URL bertanda tangan? (8) Apakah salin paket (F1-05.1) kini ikut menyalin soal?
- Dampak bila salah: struktur soal dan kunci menjadi dasar penilaian (ADR-0006), import/export DOCX (QB-08, QB-10), dan paper siswa (SEC-001), sehingga mengubah kolom atau struktur per tipe setelah soal tersimpan butuh migrasi data; ID opsi yang berganti saat disunting dapat memutus jawaban siswa; aturan ubah yang salah membuka soal ujian guru lain.
- Opsi yang terlihat: (a) **Kolom `questions`:** `package_id` (FK komposit ke paket), `type` (`multiple_choice`, `complex_multiple_choice`, `true_false`, `multiple_true_false`, `matching`, `essay`), `content` (Markdown, wajib, dipangkas, 1–50.000 karakter), `explanation` (pembahasan/rubrik Markdown, opsional, maksimal 50.000 karakter), `weight` (bobot skor `numeric(6,2)` > 0, bawaan 1), `sort_order` (integer), `created_by`, `created_at`, `updated_at`, `deleted_at`; `type` tidak boleh diubah setelah soal dibuat; `passage_id` ditambahkan F1-05.3. **Per tipe:** `multiple_choice` 2–10 opsi dengan tepat satu `is_correct`; `complex_multiple_choice` 2–10 opsi dengan minimal satu `is_correct`; `true_false` tepat dua opsi (misalnya "Benar" dan "Salah") dengan tepat satu `is_correct`; ketiganya di `question_options(tenant_id, id, question_id, sort_order, content, is_correct)`; `multiple_true_false` 1–20 pernyataan di `question_statements(tenant_id, id, question_id, sort_order, content, is_true)` dengan `is_true` wajib; `matching` 2–20 pasangan di `question_pairs(tenant_id, id, question_id, sort_order, left_content, right_content)`; `essay` tanpa opsi; isi opsi, pernyataan, dan tiap sisi pasangan dipangkas, 1–5.000 karakter; jenis turunan yang tidak cocok dengan tipe (misalnya pasangan pada soal PG) ditolak `validation_failed`. **Kunci:** soal PG, PG Kompleks, atau Benar/Salah tanpa satu pun opsi benar ditolak `422 missing_answer_key` dengan `details.numbers` berisi nomor soal; jumlah opsi benar yang salah selain itu (dua kunci pada PG) ditolak `validation_failed` pada field opsi. **Kembar:** dua opsi, dua pernyataan, atau dua sisi kiri atau kanan pasangan dalam satu soal yang isinya sama setelah dipangkas, spasi diringkas, dan tanpa membedakan huruf besar-kecil ditolak `422 duplicate_options` dengan `details.numbers` berisi nomor soal. **Nomor dan urutan:** `sort_order` soal baru = maksimum `sort_order` paket + 1, diambil dengan mengunci baris paket `FOR UPDATE`, sehingga pembuatan bersamaan tidak bentrok; menyunting tidak pernah mengubah `sort_order`; soal yang dihapus meninggalkan celah; nomor soal = posisi soal yang belum dihapus menurut `sort_order` (mulai 1); tidak ada endpoint ubah urutan di F1-05.2. **Rute:** `GET /admin/question-packages/{id}/questions` (cursor + `limit` bawaan 50 maksimal 200, urut `sort_order`), `POST` (201), `GET /{question_id}`, `PUT /{question_id}` (mengganti konten, bobot, pembahasan, dan seluruh opsi/pernyataan/pasangan), `DELETE /{question_id}` (soft delete, 204), semuanya di bawah `/admin/question-packages/{id}/questions`; respons memuat nomor soal. **Izin:** melihat soal mengikuti aturan lihat paket (Q-125: paket tak terlihat dijawab 404); `POST` digerbang `questions:create`, `PUT` `questions:update`, `DELETE` `questions:delete`, dan ketiganya diotorisasi pada paket induk sebagai sumber daya (ABAC-02), sehingga hanya pemilik dan cabang kurikulum yang boleh mengubah soal; penerima berbagi hanya melihat. **ID opsi saat disunting:** opsi/pernyataan/pasangan yang dikirim dengan `id` miliknya dipertahankan dan diperbarui, yang tanpa `id` dibuat baru, dan yang tidak dikirim dihapus, sehingga ID yang dirujuk jawaban tetap ada; `package_locked` ditambahkan oleh tugas yang membuat `exam_participants`. **Media:** konten Markdown merujuk media sebagai `media:{media_id}` (misalnya `![](media:0193...)`); server memeriksa rujukan itu ada di `media_assets` tenant (field tidak sah bila tidak ada) dan respons detail soal memuat `media: {media_id: url}` berisi URL bertanda tangan 60 menit (BE §14). **Salin:** salin paket kini juga menyalin soal yang belum dihapus beserta opsi, pernyataan, dan pasangannya dengan ID baru dan urutan sama. **Audit:** `question:create`, `question:update`, `question:delete` dengan `package_id` di `details`. (b) Sama dengan (a), tetapi `PUT` mengganti seluruh opsi/pernyataan/pasangan dengan ID baru (lebih sederhana; aman karena paket terkunci setelah ada peserta, tetapi baru berlaku setelah `package_locked` diterapkan). (c) Sama dengan (a), tetapi rujukan media dan URL bertanda tangan ditunda ke tugas editor (QB-04), sehingga F1-05.2 menyimpan Markdown apa adanya tanpa pemeriksaan rujukan.
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-127 · ANSWERED · 2026-12-19
- Tugas: F1-05.3
- Dokumen: PRD QB-05 (wacana multimedia: gambar dengan lebar kustom, audio, video (file atau URL), LaTeX, statistik media; wacana tetap terpilih setelah simpan soal); PRD 8 (tabel `passages` tanpa rincian kolom); PRD 9 (`/admin/passages`, izin `questions:*`, tanpa rincian rute); kriteria penerimaan F1-05.3 (gambar, audio, dan video, berkas atau URL, dirujuk lewat `media_id`, bukan URL mentah); BE §14 (konten menyimpan rujukan `media_id`; URL bertanda tangan 60 menit untuk staf diterbitkan di DTO wacana); FE §`MarkdownRenderer` (gambar berlebar `![alt|lebar](…)`, audio/video kustom); PRD 12 (ETL menulis ulang tautan media di konten wacana v1.6); Q-126 (a) (`passage_id` di `questions` ditambahkan F1-05.3; rujukan `media:{media_id}` diperiksa; salin paket menyalin soal); Q-125 (a) (paket: visibilitas, hak ubah ABAC-02, `in_use` untuk data yang masih dipakai)
- Pertanyaan: (1) Kolom `passages`: apakah wacana milik satu paket soal (`package_id`) atau berdiri sendiri di tenant; apakah ada judul; berapa batas panjang konten? (2) Lebar gambar disimpan di mana: di sintaks Markdown `![alt|lebar](media:{id})` atau kolom terpisah? (3) "Video (file atau URL)": apakah URL video eksternal (misalnya YouTube) diizinkan, padahal kriteria penerimaan mewajibkan rujukan lewat `media_id`? (4) "Statistik media" itu apa dan dihitung di mana? (5) Bagaimana soal dikaitkan ke wacana (`questions.passage_id`), apakah wacana harus dari paket yang sama, dan apa yang terjadi saat wacana yang dipakai soal dihapus? (6) Rute dan izin `/admin/passages`, apakah daftar dipaginasi dan difilter paket? (7) Apakah salin paket ikut menyalin wacana, dan apa aksi audit-nya?
- Dampak bila salah: wacana dirujuk soal dan ikut ke paper siswa, import/export DOCX (QB-08, QB-10), dan ETL v1.6 (PRD 12); mengubah kepemilikan wacana (per paket atau per tenant) setelah data tersimpan butuh migrasi; menerima URL eksternal melanggar BE §14 dan membuka konten di luar kendali tenant; aturan ubah yang salah membuka wacana paket guru lain.
- Opsi yang terlihat: (a) **Kolom `passages`:** `package_id` (wajib, FK komposit ke paket; wacana milik satu paket dan ikut aturan lihat dan ubah paketnya), `title` (wajib, dipangkas, 1–200 karakter, tidak harus unik), `content` (Markdown, wajib, dipangkas, 1–50.000 karakter), `created_by`, `created_at`, `updated_at`, `deleted_at`. **Lebar gambar:** ditulis di Markdown sesuai `MarkdownRenderer` (`![alt|lebar](media:{id})`), tanpa kolom terpisah; server tidak menafsirkan lebar. **Media:** semua gambar, audio, dan video dirujuk `media:{media_id}` dan diperiksa seperti soal (Q-126: ada di `media_assets` tenant, kategori `media`, belum dihapus; field `content` tidak sah bila tidak); "video URL" berarti video yang diunggah lewat `POST /admin/media` lalu dirujuk ID-nya, URL video eksternal tidak didukung (BE §14); respons detail memuat `media: {media_id: url}` berisi URL bertanda tangan 60 menit. **Statistik media:** respons wacana memuat `media_stats: {image, audio, video}`, jumlah rujukan media unik per jenis (`media_assets.kind`), dihitung saat dibaca. **Soal:** kolom `questions.passage_id` (opsional, FK komposit ke `passages`), diisi lewat field `passage_id` pada `POST`/`PUT` soal dan dikembalikan di respons soal; wacana harus milik paket yang sama dan belum dihapus, selain itu `validation_failed` (`passage_id` `invalid`); "wacana tetap terpilih setelah simpan soal" adalah perilaku frontend. **Hapus:** soft delete; wacana yang masih dipakai soal yang belum dihapus ditolak `validation_failed` (`id` `in_use`, seperti Q-125). **Rute:** `GET /admin/passages?package_id=…` (`package_id` wajib, cursor + `limit` bawaan 50 maksimal 200, urut `created_at, id`), `POST /admin/passages` (201, body memuat `package_id`), `GET /admin/passages/{id}`, `PUT /admin/passages/{id}` (mengganti `title` dan `content`; paket tidak dapat dipindah), `DELETE /admin/passages/{id}` (204). **Izin:** melihat mengikuti aturan lihat paket (paket tak terlihat atau wacana tak ada dijawab 404); `POST` digerbang `questions:create` pada tenant lalu diotorisasi `questions:update` pada paket (seperti soal), `PUT` `questions:update`, `DELETE` `questions:delete`, ketiganya pada paket induk (ABAC-02), sehingga penerima berbagi hanya melihat; `package_locked` menyusul bersama soal. **Salin:** salin paket juga menyalin wacana yang belum dihapus dengan ID baru, dan `passage_id` soal salinan menunjuk wacana salinan. **Audit:** `passage:create`, `passage:update`, `passage:delete` dengan `package_id` di `details`. (b) Sama dengan (a), tetapi wacana berdiri sendiri di tenant (tanpa `package_id`) dan dapat dipakai soal dari paket mana pun; melihat dan mengubah wacana mengikuti pembuatnya (ABAC-02 pada wacana), dan salin paket tidak menyalin wacana. (c) Sama dengan (a), tetapi URL video eksternal `https://` diizinkan di konten (disimpan apa adanya, tanpa `media_id`), yang menyimpang dari kriteria penerimaan dan BE §14.
- Jawaban: (a) — pemilik produk, 2026-12-19.

## Q-128 · ANSWERED · 2026-12-21
- Tugas: F1-08.1
- Dokumen: PRD EXM-01 (judul, mapel, jenis ujian, paket soal dari bank, durasi, KKM); PRD EXM-02 (kartu KKM, Acak Soal, Acak Opsi, Tampil Nilai, Tampil Token); PRD EXM-03 (token 6 digit otomatis; `hide_token` bawaan tampil; halaman konfirmasi tidak pernah menerima token); PRD 8 (`exams.hide_token`, `religion_filter`, `kkm`, `shuffle_questions`, `shuffle_options`, `show_score`, `late_cut`, `token`, `parent_exam_id` + `kind`; tabel `exam_questions` tanpa rincian kolom); PRD 9 (`/admin/exams` CRUD, `POST /admin/exams/:id/derive`, izin `exams:*`); PRD 3.5 ABAC-02 (Guru hanya mengubah ujian miliknya) dan atribut "status ujian"; katalog izin (`exams:view` bercakupan tenant/exam/class/subject, `exams:create` tenant/subject, `exams:update` dan `exams:delete` tenant/exam/subject; Pengawas dan Proktor punya `exams:view`); skema Cedar `Exam { owner, status }`; `ExamRef { owner, status, class_id, subject_id }` diisi tugas yang membuat tabel ujian; F1-08.2 membawa `exam_session_windows`, `exam_classes`, `religion_filter`, `late_cut`; F3-07 membawa Remedial/Susulan (EXM-09); F1-05.4 membawa `package_locked`; F1-15.4 membawa halaman form dua tab
- Pertanyaan: (1) Kolom `exams` di F1-08.1: batas judul, durasi, dan KKM; apakah mapel dan jenis ujian harus sama dengan paket; bawaan kartu pengaturan; apakah `kind`/`parent_exam_id` dibuat sekarang? (2) Isi dan cara pengisian `exam_questions`: salinan soal paket, pilihan sebagian soal, atau lainnya? (3) Token: dibangkitkan bagaimana, harus unik atau tidak, bisa dibuat ulang lewat apa, dan siapa yang menerima token di respons admin? (4) Status ujian (atribut Cedar `status`): apakah ada kolom status, dan nilainya apa? (5) Siapa melihat ujian mana (Guru, Pengawas/Proktor, cabang kurikulum/admin, penugasan bercakupan), dan apa jawaban untuk ujian yang tidak terlihat? (6) Rute, paginasi, izin, hapus, dan perlakuan paket yang dipakai ujian? (7) Aksi audit?
- Dampak bila salah: ujian menjadi induk sesi, peserta, jawaban, dan hasil (F1-08.2, F1-10.1, F1-11.x, F3), sehingga mengubah kolom atau isi `exam_questions` setelah ujian berjalan butuh migrasi; token yang bocor ke peran yang salah atau ke halaman konfirmasi melanggar EXM-03/SEC-011; aturan lihat dan ubah yang salah membuka ujian guru lain atau menyembunyikan ujian dari Pengawas.
- Opsi yang terlihat: (a) **Kolom `exams`:** `title` (wajib, dipangkas, 1–200 karakter, tidak harus unik), `subject_id` dan `exam_type_id` (wajib, FK komposit; harus sama dengan mapel dan jenis ujian paket, selain itu `validation_failed` pada field itu), `package_id` (wajib, FK komposit; paket belum dihapus dan terlihat oleh pelaku menurut aturan lihat paket Q-125, selain itu `package_id` `invalid`), `duration_minutes` (integer 1–1440), `kkm` (integer 0–100), `shuffle_questions`, `shuffle_options`, `show_score` (boolean, bawaan `false`), `hide_token` (boolean, bawaan `false` = token tampil), `token` (6 digit), `created_by`, `created_at`, `updated_at`, `deleted_at`; `religion_filter` dan `late_cut` ditambahkan F1-08.2, `kind` dan `parent_exam_id` ditambahkan F3-07. **`exam_questions(tenant_id, exam_id, question_id, sort_order)`:** daftar soal ujian, berisi seluruh soal paket yang belum dihapus dengan urutan paket; diisi saat ujian dibuat atau `package_id` diganti, dan disinkron dalam transaksi yang sama saat soal ditambah atau dihapus dari paket yang dipakai ujian (sebelum ada peserta; setelahnya paket terkunci lewat F1-05.4); respons ujian memuat `question_count`. **Token:** 6 digit angka dari CSPRNG saat ujian dibuat, tidak harus unik; dibuat ulang lewat field `regenerate_token: true` pada `PUT`; dikembalikan di respons admin (daftar dan detail) kepada siapa pun yang boleh melihat ujian itu; endpoint siswa yang memakai `hide_token` dibuat F1-11.1. **Status:** tidak ada kolom status di F1-08.1; atribut Cedar `status` diisi `"draft"` sampai F1-08.2/F1-10.1 menurunkan status dari jendela sesi dan peserta, dan belum ada kebijakan yang memakainya. **Lihat:** mengikuti cakupan grant `exams:view` (RBAC): cakupan tenant melihat semua ujian tenant (termasuk Guru, Pengawas, dan Proktor; ABAC-02 hanya membatasi ubah dan hapus), cakupan `exam`/`exam_session`/`exam_room` melihat ujian itu, cakupan `subject` melihat ujian bermapel itu, cakupan `class` menunggu `exam_classes` (F1-08.2); ujian yang tidak ada atau tidak terlihat dijawab 404; `ExamRef.subject_id` = mapel ujian, `class_id` = `None` sampai F1-08.2. **Rute:** `GET /admin/exams` (cursor + `limit` bawaan 50 maksimal 200, urut `created_at, id`), `POST /admin/exams` (201), `GET /admin/exams/{id}`, `PUT /admin/exams/{id}` (mengganti semua field yang dapat diubah), `DELETE /admin/exams/{id}` (soft delete, 204; penolakan karena sudah ada peserta menyusul F1-10.1). **Izin:** `POST` digerbang `exams:create` pada tenant; `PUT` `exams:update` dan `DELETE` `exams:delete` diotorisasi pada ujian sebagai sumber daya (ABAC-02: hanya pemilik dan cabang kurikulum). **Paket yang dipakai:** menghapus paket yang masih dipakai ujian yang belum dihapus ditolak `validation_failed` (`id` `in_use`). **Audit:** `exam:create`, `exam:update` (`details` memuat `token_regenerated` bila token dibuat ulang, tanpa nilai token), `exam:delete`. (b) Sama dengan (a), tetapi `exam_questions` tidak disinkron dengan paket: isinya salinan soal paket saat ujian dibuat atau saat ujian disimpan ulang, sehingga soal yang ditambahkan ke paket sesudahnya baru masuk ujian setelah ujian disimpan lagi. (c) Sama dengan (a), tetapi Guru yang bukan cabang kurikulum hanya melihat ujian miliknya (seperti paket Q-125), sedangkan Pengawas dan Proktor bercakupan tenant tetap melihat semua ujian.
- Jawaban: (a) — pemilik produk, 2026-12-21.

## Q-129 · ANSWERED · 2026-12-21
- Tugas: F1-08.2; memengaruhi F1-08.3/F1-10.1 (peserta), F1-09 (`exam_time`), F1-11.1, F1-15.4 (form ujian), F3-07 (remedial mewarisi agama)
- Dokumen: PRD EXM-05 (peserta dari kelas berbasis ID kelas), EXM-06 (sesi dengan waktu mulai/selesai, urutan alami), EXM-07 (potong keterlambatan), EXM-08 (agama dari pengaturan tenant, ejaan lain dikenali, tanda *Khusus {agama}*); PRD 8 (`exam_classes`, `exam_session_windows`, `exams.religion_filter`, `late_cut`; tanpa rincian kolom); PRD 9 (hanya `/admin/exams` CRUD, `GET /admin/access/constraints` tanpa ubah); PRD 3.4 (SSD pembuat paket ↔ Pengawas ujian itu, bawaan mati, dapat diubah tenant; prasyarat `exam_room`/`exam_session` "yang memang dipakai ujian itu"); BE §9.3, §9.5 (prasyarat di `AssignRole`; SSD konflik kepentingan baris sistem `sod_constraints` bawaan `enabled = false`), §13.2 (`session_window[start, end]`, `late_cut_enabled`); Q-059, Q-061 (`ssd_package_author_proctor`, `prerequisite_scope`); Q-128 (ujian F1-08.1, aturan lihat cakupan `class` menunggu tugas ini); `tenant_settings.religions`; migrasi 0015 (`natural_sort`)
- Pertanyaan: Bagaimana bentuk kolom dan aturan jadwal sesi, kelas peserta, filter agama, potong keterlambatan, prasyarat cakupan ruang/sesi, dan SSD pembuat paket ↔ Pengawas?
- Dampak bila salah: jadwal atau peserta tersimpan tidak konsisten dengan master, Pengawas ditugaskan ke ruang yang tidak dipakai ujian, atau konflik kepentingan tidak dapat dinyalakan sekolah.
- Opsi yang terlihat:
  - (a)
    - **Isian ujian.** `POST`/`PUT /admin/exams` (ganti penuh) menerima `session_windows: [{session_slot_id, starts_at, ends_at}]`, `class_ids: [uuid]`, `religion_filter: string | null`, `late_cut: bool` (bawaan `false`); semuanya boleh kosong selama ujian belum berjalan (kelengkapan dicek saat ujian diaktifkan, F1-10.1). Respons detail dan daftar memuatnya, dengan `session_windows` urut alami nama sesi (`natural_sort`) beserta `session_slot_name`.
    - **`exam_session_windows(tenant_id, exam_id, session_slot_id, starts_at timestamptz, ends_at timestamptz)`**: PK `(tenant_id, exam_id, session_slot_id)`, `ends_at > starts_at`, FK komposit ke `exams` dan `exam_session_slots`. Waktu dikirim RFC 3339 dengan offset. Sesi yang tidak ada/terhapus → `session_windows[i].session_slot_id` `invalid`; sesi ganda → `duplicate`; `ends_at <= starts_at` → `session_windows[i].ends_at` `invalid`; isian kosong → `required`. Jendela antarsesi boleh tumpang tindih.
    - **`exam_classes(tenant_id, exam_id, class_id)`**: PK ketiganya, FK komposit ke `exams` dan `classes`. Kelas tidak ada/terhapus → `class_ids[i]` `invalid`; ganda → `duplicate`. Tingkat kelas tidak harus sama dengan tingkat paket.
    - **`religion_filter text NULL`**: NULL = *Semua agama*. Nilai dicocokkan tanpa membedakan huruf besar/kecil dan spasi tepi dengan `tenant_settings.religions`, lalu disimpan dengan ejaan daftar tenant; ejaan lain dikenali lewat tabel alias tetap di domain (`Budha`, `Buda` → `Buddha`; `Kong Hu Cu`, `Khonghucu`, `Konghuchu` → `Konghucu`; `Protestan`, `Kristen Protestan` → `Kristen`; `Katholik` → `Katolik`), hanya bila hasil alias ada di daftar tenant. Selain itu → `religion_filter` `invalid`. Tanda *Khusus {agama}* dibentuk frontend dari kolom ini (F1-15.4).
    - **`late_cut boolean NOT NULL DEFAULT false`**, dipakai `exam_time` (F1-09).
    - **Aturan lihat cakupan `class`** (lanjutan Q-128): grant `exams:view` bercakupan `class` melihat ujian yang memuat kelas itu di `exam_classes`. `ExamRef.class_id` tetap `None` karena izin ubah/hapus ujian tidak bercakupan kelas.
    - **Master terpakai.** Hapus kelas atau sesi ujian yang dirujuk ujian belum terhapus → `validation_failed` `id` `in_use` (pola Q-125). Ruang tidak dirujuk tabel ujian.
    - **Prasyarat penugasan (`AssignRole`).** Cakupan `exam`/`exam_session`/`exam_room` merujuk ujian yang ada dan belum terhapus, selain itu 404 `exam`. Sesi "dipakai ujian" = sesi yang punya baris di `exam_session_windows` ujian itu. Ruang "dipakai ujian" = ruang yang ditempati (`students.room_id`) minimal satu siswa aktif di kelas peserta ujian yang memenuhi `religion_filter`. Selain itu → `constraint_violation` `prerequisite_scope`. Prasyarat hanya dicek saat penugasan dibuat; mengubah jadwal atau kelas kemudian tidak mencabut penugasan.
    - **SSD pembuat paket ↔ Pengawas.** Satu baris sistem `sod_constraints` per tenant (`kind = 'ssd'`, `role_ids = {guru, pengawas}`, `max_count = 1`, `is_system = true`, `enabled = false`), di-seed `SeedSystemRoles`/`ezcbt-migrator seed-system-roles`, dan dikenali sebagai baris SSD sistem yang tidak memuat peran siswa. Baris ini tidak dihitung sebagai SSD peran biasa; bila `enabled`, penugasan peran `pengawas` bercakupan `exam`/`exam_session`/`exam_room` kepada pemilik paket ujian itu ditolak `constraint_violation` `ssd_package_author_proctor` dengan `details.constraint_id`, dan `PUT /admin/exams/{id}` yang mengganti paket ke paket milik Pengawas ujian itu ditolak dengan galat yang sama. Rute untuk menyalakan baris ini belum ada di PRD 9 (`GET /admin/access/constraints` hanya membaca); sampai rute itu dibuat, sakelar diubah lewat basis data, dan tes menyalakannya langsung.
    - **Audit** tetap `exam:create`/`exam:update` tanpa aksi baru.
  - (b) Seperti (a), tetapi sakelar SSD disimpan sebagai kolom `tenant_settings.ssd_package_author_proctor boolean DEFAULT false`, bukan baris `sod_constraints`.
  - (c) Jadwal dan kelas peserta lewat subrute terpisah (`PUT /admin/exams/{id}/session-windows`, `PUT /admin/exams/{id}/classes`), yang harus ditambahkan ke PRD 9 lewat PR dokumen lebih dulu.
- Jawaban: (a) — pemilik produk, 2026-12-21.

## Q-130 · ANSWERED · 2026-12-21
- Tugas: F1-10.1; memengaruhi F1-11.1 (mulai), F1-12.2 (submit), F1-14.1 (blokir), F1-05.4 (paket terkunci setelah ada peserta), Live Monitoring (PRC-01, 05..08, 10, 12)
- Dokumen: PRD EXM-11 dan 6.5 (diagram "mesin status peserta · 5 status, 8 perpindahan" hanya tertanam sebagai placeholder, daftar perpindahannya tidak tertulis; "Keluarkan dari `selesai` tidak diizinkan, `sudah_login` ditentukan oleh presence"); PRD PRC-01, 05, 06, 07, 08, 10, 12; PRD 8 (`exam_participants.status`, `started_at`, `finished_at`, `strike_reset_at`, indeks `(tenant_id, exam_id, status)`); BE §5.3, §7.2 (`invalid_transition` 409), §7.4 (Sudah Masuk = presence + `terjadwal`), §13.3, §13.5, §13.6
- Pertanyaan: (1) Apa lima status dan delapan perpindahan diagram EXM-11, beserta nama event-nya? (2) Kolom `exam_participants` dan kapan barisnya dibuat? (3) Kolom `participant_status_history` dan bentuk pelaku? (4) Apa cakupan F1-10.1: apakah ada endpoint?
- Dampak bila salah: perpindahan yang sah ditolak (atau yang terlarang diterima) di mulai, submit, blokir, buka blokir, buka kembali, dan keluarkan; jejak status tidak bisa dipakai untuk audit PRC-12; tugas F1-11.1, F1-12.2, F1-14.1 dibangun di atas mesin status yang keliru.
- Opsi yang terlihat:
  - (a)
    - **Status** (`text` + CHECK): `terjadwal`, `berlangsung`, `diblokir`, `selesai` disimpan; status kelima `sudah_login` tidak disimpan, diturunkan dari presence + `terjadwal` (BE §7.4), sehingga tidak ada perpindahan ke/dari `sudah_login`.
    - **Delapan perpindahan** `domain::participant::transition(from, event) -> Result<to, DomainError::InvalidTransition>`:
      1. `terjadwal` → `berlangsung` — `start` (siswa mulai, F1-11.1)
      2. `berlangsung` → `diblokir` — `block` (strike mencapai batas, sistem, F1-14.1)
      3. `diblokir` → `berlangsung` — `unblock` (Buka blokir, staf, PRC-05)
      4. `berlangsung` → `selesai` — `submit` (siswa), `force_submit` (staf, PRC-07), `auto_submit` (sistem waktu habis, PRC-10)
      5. `diblokir` → `selesai` — `force_submit`, `auto_submit` (PRC-07, PRC-10)
      6. `selesai` → `berlangsung` — `reopen` (Buka Kembali mode Lanjutkan, staf, PRC-06)
      7. `berlangsung` → `terjadwal` — `kick` (Keluarkan, staf, PRC-08)
      8. `diblokir` → `terjadwal` — `kick`
      Selain itu `invalid_transition` (termasuk `kick` dari `selesai`, `submit` dari `diblokir`, dan event apa pun ke status yang sama).
    - **`exam_participants(tenant_id, id, exam_id, student_id, status, started_at, finished_at, strike_reset_at, created_at, updated_at)`**: PK `(tenant_id, id)`, FK komposit ke `exams` dan `students`, UNIQUE `(tenant_id, exam_id, student_id)`, indeks `(tenant_id, exam_id, status)`, RLS. Bawaan `terjadwal`. `started_at` diisi saat `start` pertama dan tidak berubah oleh `kick`/`reopen`; `finished_at` diisi saat masuk `selesai` dan dikosongkan oleh `reopen`; `strike_reset_at` diisi `unblock` (dipakai F1-14.1).
    - **Pembuatan baris**: belum ada tabel daftar peserta tersendiri; peserta = siswa aktif di `exam_classes` yang memenuhi `religion_filter` (Q-129). Baris `exam_participants` dibuat malas berstatus `terjadwal` saat pertama dibutuhkan (mulai di F1-11.1), dengan `INSERT … ON CONFLICT DO NOTHING`; siswa tanpa baris dianggap `terjadwal`.
    - **`participant_status_history(tenant_id, id, participant_id, from_status, to_status, event, actor_type, actor_id, created_at)`**: PK `(tenant_id, id)`, FK komposit ke `exam_participants`, `actor_type` `user` | `system`, `actor_id` wajib untuk `user` dan NULL untuk `system` (CHECK), append-only (app hanya `SELECT, INSERT`), RLS. Pembuatan baris `terjadwal` tidak dicatat.
    - **Cakupan F1-10.1**: tanpa endpoint baru. Domain (`ParticipantStatus`, `ParticipantEvent`, `transition`), port aplikasi `ParticipantStore { ensure(exam, student), transition(participant, event, actor) }` yang mengunci baris `FOR UPDATE`, memanggil `transition`, memperbarui kolom waktu, dan menulis jejak dalam satu transaksi; tes domain (semua 4×8 pasangan), tes infrastruktur (jejak + pelaku, penolakan tanpa perubahan), fixture isolasi. Endpoint dan event realtime `participant_status` ditambahkan oleh tugas pemakainya (F1-11.1, F1-12.2, F1-14.1, Live Monitoring).
  - (b) Seperti (a), tetapi `sudah_login` disimpan sebagai status (perpindahan `login` `terjadwal` → `sudah_login` dan `sudah_login` → `berlangsung`), sehingga presence menulis ke PostgreSQL.
  - (c) Seperti (a), tetapi baris `exam_participants` dibuat serentak untuk semua peserta saat ujian disimpan/diaktifkan dan disinkronkan ulang saat kelas atau filter agama berubah.
- Jawaban: (a) — pemilik produk, 2026-12-21.

## Q-131 · ANSWERED · 2026-12-22
- Tugas: F1-11.1; memengaruhi F1-11.2 (paper/state), F1-12.1 (simpan jawaban), F1-13.1 (dashboard siswa), F1-05.4 (paket terkunci setelah peserta mulai), F1-09 (`exam_time`)
- Dokumen: PRD 9 (`GET /student/exams`, `POST /student/exams/:id/start` (token)), STU-01 (tab Akan Datang/Tersedia, Berlangsung, Selesai, Semua; token bila diizinkan; lencana *Diblokir*), STU-04, EXM-03, EXM-04, EXM-05..08, 8 (`participant_question_orders`); BE §6.4 (DTO siswa di `api::student::dto`), §7.1 (`token_invalid` 422, `token_rate_limited` 429, `exam_not_open` 409, `invalid_transition` 409), §7.3 (`participant_status`), §8.5 (`t:{tid}:rl:token:{participant}` 5 gagal → 15 menit), §13.1, §13.2 (batas jendela, Q-001); FE §11.1; katalog izin (`exams:take`); Q-129, Q-130
- Pertanyaan: (1) Siapa peserta ujian dan jendela waktu mana yang berlaku baginya? (2) Isi respons `GET /student/exams`? (3) Urutan pemeriksaan dan kode galat `POST …/start`, termasuk saat status sudah `berlangsung`, `diblokir`, atau `selesai`? (4) Bentuk `participant_question_orders` dan apa saja yang diacak? (5) Respons `start` dan event realtime?
- Dampak bila salah: siswa melihat ujian yang bukan miliknya atau tidak melihat ujiannya, token terbuka saat `hide_token` menyala, percobaan token tidak terbatas, urutan soal berbeda antarperangkat, atau F1-11.2/F1-12.1 dibangun di atas bentuk urutan yang keliru.
- Opsi yang terlihat:
  - (a)
    - **Peserta** = siswa dengan akun aktif (`users.status = 'active'`, `students.deleted_at IS NULL`) yang kelasnya ada di `exam_classes`, agamanya memenuhi `religion_filter` (NULL = semua), dan sesinya (`students.session_slot_id`) punya baris di `exam_session_windows` ujian itu; ujian belum dihapus. Jendela peserta = jendela sesinya. Siswa tanpa sesi atau yang sesinya tidak dijadwalkan bukan peserta.
    - **`GET /student/exams`** (izin `exams:take`): semua ujian tempat siswa menjadi peserta, tanpa paginasi (daftar kecil), urut `starts_at` lalu judul: `{items: [{id, title, subject_name, exam_type_name, duration_minutes, question_count, religion_filter, session_slot_name, starts_at, ends_at, status, token}], server_now}`. `status` = status `exam_participants` atau `terjadwal` bila belum ada baris; `token` hanya bila `hide_token = false`, selain itu `null` (EXM-03). Pembagian tab dilakukan klien dari `status`, `starts_at`, `ends_at`, dan `server_now`.
    - **`POST /student/exams/{id}/start`** body `{token}`, urutan pemeriksaan:
      1. bukan peserta (atau ujian tidak ada/terhapus) → 404 `exam`;
      2. baris peserta dibuat (`ensure`, Q-130);
      3. `t:{tid}:rl:token:{participant}` sudah 5 → 429 `token_rate_limited` dengan `Retry-After` sisa waktu;
      4. di luar jendela sesi (`now < starts_at` atau `now > ends_at`; tambahan waktu ke batas jendela menunggu Q-001/F1-09) → 409 `exam_not_open`;
      5. token salah (dibandingkan waktu konstan, spasi tepi dipangkas) → penghitung naik (`INCR`, `EXPIRE 900` pada gagal pertama) → 422 `token_invalid`; gagal ke-5 sudah 429 pada percobaan berikutnya; token benar menghapus penghitung;
      6. status `terjadwal` → perpindahan `start` (pelaku siswa); `berlangsung` → 200 tanpa perpindahan (melanjutkan, misalnya setelah memuat ulang); `diblokir` dan `selesai` → 409 `invalid_transition`.
      Bila Dragonfly tidak tersedia, `start` ditolak 503 seperti login siswa (Q-040), agar batas EXM-04 tidak terlewati.
    - **`participant_question_orders(tenant_id, participant_id, question_id, position, option_ids uuid[], pair_ids uuid[])`**: PK `(tenant_id, participant_id, question_id)`, UNIQUE `(tenant_id, participant_id, position)`, FK komposit ke `exam_participants` dan `questions`, RLS, app `SELECT, INSERT`. Dibuat sekali pada `start` pertama dalam transaksi yang sama dengan perpindahan, dari `exam_questions` saat itu; tidak dibuat ulang oleh Keluarkan/Buka Kembali. CSPRNG (`rand` dengan `ThreadRng`):
      - urutan soal diacak bila `shuffle_questions`, selain itu `exam_questions.sort_order`;
      - `option_ids` = opsi `multiple_choice` dan `complex_multiple_choice`, diacak bila `shuffle_options`; opsi `true_false` dan pernyataan `multiple_true_false` tetap urut `sort_order` (`option_ids` kosong untuk tipe selain PG/PG Kompleks/Benar-Salah, dan urut `sort_order` untuk Benar-Salah);
      - `pair_ids` = urutan sisi kanan `matching`, selalu diacak (pengganti "seed rahasia" BE §13.1 dalam bentuk permutasi tersimpan yang tidak pernah dikirim sebagai kunci); kosong untuk tipe lain.
    - **Respons `start`** 200 `{participant_id, status, started_at, server_now}`; paper dan tenggat di `GET …/paper` dan `GET …/state` (F1-11.2, F1-09). Perpindahan `start` menyiarkan `participant_status` `{participant_id, exam_id, student_id, status}` ke `t:{tid}:exam:{eid}:staff` sesudah commit (gagal siar tidak membatalkan mulai). Tanpa audit baru (jejak di `participant_status_history`).
  - (b) Seperti (a), tetapi `start` dari `berlangsung` juga ditolak `invalid_transition` (melanjutkan hanya lewat `GET …/state`).
  - (c) Seperti (a), tetapi `participant_question_orders` menyimpan satu baris per peserta berisi `jsonb` (urutan soal, opsi, dan seed acak pasangan kanan) alih-alih baris per soal.
- Jawaban: (a) — pemilik produk, 2026-12-22.

## Q-132 · ANSWERED · 2026-12-23
- Tugas: F1-11.2; memengaruhi F1-12.1 (simpan jawaban, termasuk bentuk jawaban menjodohkan), F1-13.2 (halaman pengerjaan), F1-09.1 (`exam_time`)
- Dokumen: PRD 9 (`GET /student/exams/:id/paper`, `GET /student/exams/:id/state`; paper "tanpa `is_correct` dan tanpa pasangan kunci menjodohkan"), 6.4 (SEC-001), STU-04, 10.2 (p95 `/paper` < 500 ms untuk 50 soal); BE §13.1 ("versi jawaban terakhir per soal disertakan"), §13.2 (rumus tenggat), §14 (URL media paper berlaku sampai tenggat peserta + 60 menit); FE §11.2 (`server_now`, `deadline` dari server); TASKLIST F1-11.2
- Pertanyaan: (1) Status peserta mana yang boleh membuka `/paper`, dan galatnya? (2) Isi respons `/paper`: field soal, wacana, media, dan apa yang tidak dikirim? (3) Bagaimana sisi kanan menjodohkan disajikan dan dirujuk jawaban tanpa membocorkan pasangan (ID pasangan kiri = ID pasangan kanan)? (4) Nilai `deadline` dan masa berlaku URL media selama `domain::exam_time` (F1-09.1) masih BLOCKED oleh Q-004/Q-001? (5) "Versi jawaban terakhir per soal" padahal tabel `answers` baru dibuat F1-12.1 (bergantung pada F1-11.2)? (6) Isi respons `/state`?
- Dampak bila salah: kunci jawaban bocor ke siswa (SEC-001), siswa yang diblokir atau sudah selesai tetap melihat soal, media kedaluwarsa di tengah ujian, tenggat klien berbeda dari server, atau F1-12.1/F1-13.2 dibangun di atas bentuk yang keliru.
- Opsi yang terlihat:
  - (a)
    - **Akses** (izin `exams:take`, otorisasi seperti `start`): bukan peserta (aturan Q-131) atau ujian tidak ada → 404 `exam`. `/paper` hanya untuk status `berlangsung`; `terjadwal` (belum mulai atau dikeluarkan), `diblokir`, `selesai` → 409 `invalid_transition` dengan `details.status`. `/state` untuk semua status (cara klien tahu ia diblokir atau selesai).
    - **`GET /student/exams/{id}/paper`** 200: `{participant_id, exam_id, title, started_at, deadline, server_now, questions: [...], passages: [...], media: {media_id: url}}`.
      - `questions` urut `participant_question_orders.position`: `{id, number (= position), type, content, passage_id, options: [{id, content}], statements: [{id, content}], matching: {left: [{id, content}], right: [{index, content}]} | null}`. Opsi PG/PG Kompleks/Benar-Salah urut `option_ids` tersimpan; pernyataan urut `sort_order`.
      - `passages`: wacana yang dirujuk soal di paper, tanpa duplikat, `{id, title, content}`.
      - `media`: URL bertanda tangan untuk setiap `media:{id}` di isi soal, opsi, pernyataan, sisi kiri/kanan, dan wacana.
      - **Tidak dikirim**: `is_correct`, `is_true`, pasangan kiri–kanan, `explanation` (pembahasan/rubrik memuat jawaban), `weight`, `package_id`. Tes kontrak memeriksa kunci-kunci ini tidak muncul di JSON, dan DTO berada di `api::student::dto` tanpa mengimpor DTO staf.
    - **Menjodohkan**: `left` = pasangan urut `sort_order` dengan ID pasangan; `right` = isi kanan dalam urutan `pair_ids` peserta, dirujuk dengan `index` (0, 1, …) di urutan itu, tanpa ID. Jawaban F1-12.1 berbentuk `{left_id: right_index}` dan server menerjemahkannya lewat `pair_ids` tersimpan, sehingga kunci tidak pernah dikirim.
    - **`deadline`** = rumus BE §13.2 tanpa tambahan waktu (fitur Tambah Waktu belum ada, Σ extensions = 0): `started_at + duration − (late_cut ? max(0, started_at − session.starts_at) : 0)`, dihitung fungsi domain murni yang nanti diserap `domain::exam_time` (F1-09.1, termasuk paritas v1.6). URL media berlaku sampai `deadline + 60 menit`.
    - **Versi jawaban**: belum dikirim; F1-12.1 menambahkan `version` per soal ke `/paper` (dan jawaban tersimpan ke `/state`) bersama tabel `answers`.
    - **`GET /student/exams/{id}/state`** 200: `{participant_id, status, started_at, deadline, server_now}`; `participant_id`, `started_at`, `deadline` = `null` bila belum pernah mulai (status `terjadwal`).
  - (b) Seperti (a), tetapi `deadline` = `null` sampai F1-09.1, dan URL media berlaku sampai `started_at + duration + 60 menit`.
  - (c) Seperti (a), tetapi sisi kanan menjodohkan dirujuk ID buram per peserta (HMAC atas peserta dan ID pasangan) alih-alih `index`.
- Jawaban: (a) — pemilik produk, 2026-12-23.

## Q-133 · ANSWERED · 2026-12-23
- Tugas: F1-13.1; memengaruhi F1-13.2 (halaman pengerjaan, tujuan setelah mulai), F1-14.2 (layar penuh saat mulai)
- Dokumen: PRD STU-01 (tab Akan Datang/Tersedia (bawaan), Berlangsung, Selesai, Semua; kartu ujian dengan token bila diizinkan; lencana *Diblokir*), STU-02 (isian token monospace dan peringatan tata tertib sebelum mulai), EXM-03, EXM-04; FE §4 (anggaran `/exam` < 250 KB), §11.1 ("konfirmasi + token → layar penuh + peringatan tata tertib → halaman pengerjaan"), §11.5, §14 (zona waktu tenant); Q-131 (a) (isi `GET /student/exams`, galat `POST …/start`)
- Pertanyaan: (1) Ujian mana masuk tab mana, termasuk ujian `diblokir` dan ujian yang jendelanya lewat tanpa dimulai? (2) Isi kartu dan kapan tombol aksi aktif? (3) Rute dan isi halaman konfirmasi, termasuk teks tata tertib yang tidak tertulis di dokumen mana pun? (4) Ke mana siswa diarahkan setelah mulai berhasil, padahal halaman pengerjaan (F1-13.2) belum ada, dan apakah layar penuh diminta di F1-13.1? (5) Bagaimana galat mulai ditampilkan? (6) Kapan daftar dimuat ulang?
- Dampak bila salah: siswa tidak menemukan ujian yang sedang dibuka, siswa yang diblokir tidak melihat lencananya, aturan ujian yang ditampilkan berbeda dari kebijakan sekolah, atau F1-13.2/F1-14.2 harus membongkar alur mulai.
- Opsi yang terlihat:
  - (a)
    - **Tab** (dihitung klien dari `status`, `starts_at`, `ends_at`, dan waktu server = `server_now` + selisih jam lokal, FE §11.2):
      - *Akan Datang/Tersedia* (bawaan): `terjadwal` dengan `ends_at` > sekarang (belum dibuka dan sedang dibuka), urut `starts_at`.
      - *Berlangsung*: `berlangsung` dan `diblokir` (lencana *Diblokir* merah pada yang diblokir).
      - *Selesai*: `selesai`.
      - *Semua*: semuanya, termasuk `terjadwal` yang jendelanya sudah lewat (lencana *Terlewat*).
      - Setiap tab menampilkan jumlah; tab kosong menampilkan keadaan kosong.
    - **Kartu**: judul, mapel, jenis ujian, durasi, jumlah soal, nama sesi, jendela `starts_at`–`ends_at` dalam zona waktu tenant, lencana status, dan token monospace bila `token` tidak `null`. Tombol:
      - `terjadwal` dalam jendela → *Mulai* (ke konfirmasi);
      - `terjadwal` sebelum jendela → nonaktif dengan teks "Dibuka {waktu}";
      - `berlangsung` → *Lanjutkan* (ke konfirmasi; token tetap diminta karena `start` memerlukannya, Q-131);
      - `diblokir`, `selesai`, terlewat → tanpa tombol.
    - **Konfirmasi** di `/exam/{id}/konfirmasi`: ringkasan ujian dari daftar (cache TanStack Query; dimuat ulang bila tidak ada), isian token monospace 6 karakter (`autocomplete="off"`, tanpa isi otomatis dari kartu), daftar tata tertib, centang "Saya telah membaca dan menyetujui tata tertib", tombol *Mulai Ujian* aktif bila token terisi dan dicentang.
      - **Teks tata tertib** (kunci i18n `exam.rules.*`, diturunkan dari PRD AC-01..03 dan bisa diubah pemilik produk): ujian berjalan dalam layar penuh; keluar layar penuh, pindah tab/jendela, atau meminimalkan browser dicatat sebagai pelanggaran; pelanggaran yang mencapai batas sekolah membuat ujian diblokir dan hanya pengawas yang dapat membukanya; waktu dihitung server dan tidak berhenti bila halaman ditutup; jawaban tersimpan otomatis.
    - **Setelah mulai berhasil**: ke `/exam/{id}/kerjakan`, yang di F1-13.1 berupa halaman *Sedang dibangun* (`UnderConstruction`) sampai F1-13.2. Layar penuh **tidak** diminta di F1-13.1; F1-14.2 menambahkannya pada klik *Mulai Ujian* (gestur pengguna).
    - **Galat mulai**: tampil di bawah isian token. 422 `token_invalid` → pesan `errors.token_invalid` dan isian dikosongkan; 429 `token_rate_limited` → hitung mundur dari `Retry-After` dan tombol nonaktif sampai habis; 409 `exam_not_open` atau `invalid_transition` → pesan galat dan tombol *Kembali ke daftar* (daftar dimuat ulang); 404 → halaman tidak ditemukan.
    - **Muat ulang daftar**: saat halaman dibuka, saat jendela kembali fokus, dan sekali tepat ketika ujian berikutnya dibuka atau ditutup (pengatur waktu dari `starts_at`/`ends_at`); tanpa polling berkala dan tanpa WebSocket (event siswa belum ada).
    - Semua di `features/student-exams/` tanpa dependensi baru; anggaran `/exam` < 250 KB tetap diperiksa `size-check`.
  - (b) Seperti (a), tetapi *Lanjutkan* untuk `berlangsung` langsung ke `/exam/{id}/kerjakan` tanpa konfirmasi dan tanpa token (melanjutkan lewat `/state`, bukan `start`).
  - (c) Seperti (a), tetapi tata tertib diambil dari pengaturan tenant (butuh endpoint dan kolom baru, di luar F1-13.1), dan F1-13.1 menunggu sampai itu ada.
- Jawaban: (a) — pemilik produk, 2026-12-23.

## Q-134 · ANSWERED · 2026-12-23
- Tugas: F1-14.1; memengaruhi F1-14.2 (anti-cheat klien, outbox `violation`/`indicator`), PRC-05 (buka blokir), laporan `GET /admin/exams/:id/violations` dan `/focus-indicators`
- Dokumen: PRD AC-02 (strike di server, batas tenant bawaan 5, mencapai batas → `diblokir`), AC-03 (riwayat tidak dihapus; `resolved_at/by`, `unblocked_at/by`; strike dihitung ulang sejak buka blokir), AC-04 (indikasi fokus: API fokus dipalsukan, fokus hilang tanpa *blur*, halaman tak dirender > 5 detik; bukan strike; maks. 100 per peserta), AC-06 (batas body dan rate limit per peserta), 7.3 (`violation` ke exam staff + staff, `focus_indicator` ke exam staff, `participant_status`), 8 (tabel `exam_violations`, `exam_focus_indicators`), 9 (`POST /student/exams/:id/violations`, `/indicators`); BE §8.5 (`t:{tid}:rl:violation:{participant}`, batas "Konfigurasi"), §7.2 (katalog galat tanpa kode rate limit umum), §10.4 (partisi bulanan `exam_violations`, `exam_focus_indicators`), §13.6 (`client_event_id` idempoten, strike sejak `strike_reset_at`, blokir dalam transaksi yang sama); FE §11.5 (`fullscreen_exit`, `visibilitychange` hidden, `blur`); `tenant_settings.strike_limit` (migrasi 0002); Q-130 (perpindahan `block`, pelaku sistem)
- Pertanyaan: (1) Jenis pelanggaran dan jenis indikasi fokus apa saja (nilai teks)? (2) Body dan respons kedua endpoint, termasuk pengiriman ulang `client_event_id` yang sama? (3) Status peserta mana yang boleh mengirim? (4) Bagaimana idempotensi dijamin, padahal tabel dipartisi per `created_at` sehingga UNIQUE harus memuat kolom partisi? (5) Indikasi ke-101 dan seterusnya: galat atau diabaikan? (6) Angka batas body dan rate limit, kode galat saat rate limit terlampaui (katalog hanya punya `token_rate_limited` dan `quota_exceeded`), dan perilaku saat Dragonfly mati? (7) Isi `data` event `violation` dan `focus_indicator`?
- Dampak bila salah: siswa diblokir dua kali untuk satu kejadian (outbox mengirim ulang), siswa tidak pernah diblokir karena strike dihitung salah, riwayat pelanggaran hilang, endpoint dibanjiri klien jahat, atau F1-14.2 dan laporan pengawas dibangun di atas bentuk yang berubah.
- Opsi yang terlihat:
  - (a)
    - **Jenis**: pelanggaran `fullscreen_exit`, `tab_hidden` (`visibilitychange` ke hidden, termasuk minimize), `window_blur`; indikasi `focus_api_spoofed`, `focus_lost_without_blur`, `render_stalled`. Disimpan `text` + CHECK.
    - **`exam_violations`** (partisi `RANGE (created_at)` bulanan, PK `(tenant_id, created_at, id)`, RLS tenant): `id`, `tenant_id`, `exam_id`, `participant_id`, `client_event_id uuid`, `type`, `occurred_at` (jam klien, hanya informasi), `created_at` (jam server, dasar hitungan strike), `resolved_at/by`, `unblocked_at/by` (kosong; diisi tugas buka blokir/aktifkan kembali). App hanya `SELECT` dan `INSERT` (tanpa `DELETE`; `UPDATE` kolom resolved/unblocked ditambah tugas yang memakainya). Indeks `(tenant_id, participant_id, client_event_id)`.
    - **`exam_focus_indicators`**: bentuk sama tanpa kolom resolved/unblocked; jenis indikasi.
    - **Idempotensi**: UNIQUE lintas partisi tidak mungkin tanpa `created_at`, jadi dijamin di aplikasi: baris `exam_participants` dikunci `FOR UPDATE` (urutan per peserta), lalu dicari `(participant_id, client_event_id)`; bila ada, tidak ada sisipan, tidak ada event, dan respons memakai hitungan sekarang.
    - **`POST /student/exams/{id}/violations`** (izin `exams:take`, bukan peserta → 404 `exam`): body `{client_event_id, type, occurred_at}`; hanya status `berlangsung`, selain itu 409 `invalid_transition` dengan `details.status` (klien membuang item outbox itu). Respons 200 `{recorded, strikes, strike_limit, status}`. Strike = jumlah pelanggaran peserta dengan `created_at >= strike_reset_at` (atau semua bila `strike_reset_at` kosong). Bila strike ≥ `tenant_settings.strike_limit` → perpindahan `block` (pelaku sistem, Q-130) di transaksi yang sama, `status` = `diblokir`.
    - **`POST /student/exams/{id}/indicators`**: body `{client_event_id, type, occurred_at}`; hanya `berlangsung` (409 seperti di atas). Respons 200 `{recorded, count}`. Indikasi ke-101 dan seterusnya → 200 `recorded: false` tanpa sisipan dan tanpa event (klien berhenti mengirim).
    - **Event** (setelah commit, BE §7.4): `violation` ke `exam:{id}:staff` dan `staff` dengan `data` `{exam_id, participant_id, student_id, type, strikes, strike_limit}`; `participant_status` bila diblokir; `focus_indicator` ke `exam:{id}:staff` dengan `{exam_id, participant_id, student_id, type, count}`.
    - **Batas body** 4 KB per request kedua endpoint (`Route::body_limit`).
    - **Rate limit** `t:{tid}:rl:violation:{participant}` dipakai bersama kedua endpoint: 60 request per jendela 60 detik (konstanta di kode; menjadi konfigurasi lingkungan bila dibutuhkan lewat ADR). Terlampaui → 429 `quota_exceeded` dengan `Retry-After` dan `details.scope = "violation"`. Dragonfly tidak tersedia → rate limit dilewati (dicatat `warn`), agar pelanggaran tidak hilang.
    - Partisi kedua tabel ikut dibuat `ensure_monthly_partitions` (job `partition_maintenance`).
  - (b) Seperti (a), tetapi rate limit memakai kode galat baru `violation_rate_limited` (429) lewat ADR yang menambah katalog BE §7.2, dan Dragonfly mati → 500 seperti mulai ujian.
  - (c) Seperti (a), tetapi idempotensi lewat tabel tak berpartisi `exam_event_ids` (`participant_id`, `client_event_id` UNIQUE) yang diisi bersama sisipan pelanggaran/indikasi.
- Jawaban: (a) — pemilik produk, 2026-12-23.

## Q-135 · ANSWERED · 2026-12-23
- Tugas: F1-05.4; memengaruhi F1-06.1 (import massal ke paket terkunci), F1-15.3 (badge *Tanpa Kunci*, banner jumlah), dan mulai ujian (F1-11.1)
- Dokumen: PRD QB-07 (PG, PG Kompleks, Benar/Salah tanpa kunci ditolak saat simpan, edit, dan import), QB-11 (filter Jenis Soal dan Tanpa Kunci Jawaban, badge *Tanpa Kunci*, banner jumlah), QB-12 (paket terkunci setelah ada peserta mulai/selesai; urutan soal stabil); BE §7.2 (`package_locked` 409), LOGIC-007; Q-126 (a) (rute soal, `sort_order`, kunci per tipe); Q-128 (`exam_questions` disinkron langsung dari paket saat soal ditambah atau dihapus); migrasi 0025 (`exam_participants.started_at` diisi `start` pertama dan tidak dikosongkan Keluarkan)
- Pertanyaan: (1) Kapan tepatnya paket terkunci: peserta mana (status atau `started_at`), ujian yang sudah dihapus ikut dihitung atau tidak, dan apakah kunci bisa lepas? (2) Operasi apa saja yang ditolak `package_locked`: soal (buat, ubah, hapus), wacana paket, ubah data paket, hapus paket, berbagi, salin? (3) Bagaimana mencegah balapan antara siswa mulai dan guru menyunting soal? (4) Soal mana yang dianggap *Tanpa Kunci*, padahal QB-07 sudah menolak PG, PG Kompleks, dan Benar/Salah tanpa kunci saat simpan? (5) Nama parameter filter dan bentuk jumlah untuk banner?
- Dampak bila salah: soal berubah di tengah ujian (paper peserta ikut berubah karena `exam_questions` disinkron dari paket) sehingga nilai tidak sah, guru terkunci dari paket yang sebenarnya boleh disunting, atau F1-15.3 dibangun di atas bentuk respons yang berubah.
- Opsi yang terlihat:
  - (a)
    - **Kapan terkunci**: ada ujian dengan `package_id` = paket itu (termasuk ujian yang sudah dihapus) yang punya peserta dengan `started_at` terisi, yaitu pernah mulai, termasuk yang kemudian dikeluarkan atau selesai. Kunci permanen; untuk mengubah soal, guru menyalin paket (salinan tidak terkunci).
    - **Ditolak 409 `package_locked`** (setelah pemeriksaan izin dan `not_found`): buat, ubah, hapus soal paket itu; buat, ubah, hapus wacana paket itu; import massal (F1-06.1 memakai pemeriksaan yang sama). Ubah nama/data paket, berbagi, dan salin tetap boleh; hapus paket mengikuti aturan `in_use` yang sudah ada.
    - **Balapan**: mutasi soal dan wacana mengunci baris `question_packages` `FOR UPDATE` lalu memeriksa kunci; mulai ujian mengunci baris paket ujian itu `FOR SHARE` sebelum mengisi `started_at`, dalam transaksi yang sama. Salah satu menunggu yang lain, sehingga tidak ada soal yang berubah setelah peserta pertama mulai.
    - **DTO paket** (`GET` daftar dan detail) mendapat `locked: bool`.
    - **Tanpa Kunci**: soal PG, PG Kompleks, atau Benar/Salah yang tidak punya satu pun opsi `is_correct` (data lama atau hasil migrasi; soal baru sudah ditolak QB-07). B/S Majemuk, Menjodohkan, dan Uraian tidak pernah dianggap tanpa kunci. DTO soal mendapat `missing_key: bool` untuk badge.
    - **Filter** `GET /admin/question-packages/{id}/questions?type=<tipe>&missing_key=true`: `type` salah satu dari enam nilai tipe soal (selain itu `validation_failed` `invalid`), `missing_key` hanya `true`/`false`. Cursor tetap berlaku dalam filter yang sama.
    - **Jumlah**: respons daftar mendapat `summary: {total, missing_key, by_type: {multiple_choice: n, …}}` untuk seluruh soal paket yang belum dihapus, tanpa terpengaruh filter dan halaman.
  - (b) Seperti (a), tetapi kunci dihitung hanya dari ujian yang belum dihapus, sehingga menghapus ujian melepas kunci paket.
  - (c) Seperti (a), tetapi ubah nama/data paket juga ditolak `package_locked`.
- Jawaban: (a) — pemilik produk, 2026-12-23.

## Q-136 · ANSWERED · 2026-12-24
- Tugas: F1-06.1; memengaruhi F1-15.3 (UI import dan dialog duplikat), QB-13 (import Excel), QB-16 (draft offline `duplicate_mode: skip`)
- Dokumen: PRD QB-08 (DOCX diparse di browser, divalidasi ulang di server), QB-09 (*Sama persis* vs *Mirip*; Lewati Duplikat / Impor Semua / Batal; 409 `duplicates`; cek dan simpan dalam satu transaksi dengan kunci per paket), PRD 6.4 (dua impor bersamaan file yang sama → tepat satu salinan), PRD 7.1 (`duplicates` 409, "daftar di `details`"), PRD 9 (`POST /admin/question-packages/:id/questions/bulk`, `format` docx/xlsx, `duplicate_mode` ""/skip/all, izin `questions:edit`; `Idempotency-Key` wajib pada import; "operasi panjang (import, …) mengembalikan `202` + `job_id`"); BE §12 (job `import_questions` on-demand); FE §18 (soal dikirim sebagai JSON; uji round-trip 5–400 soal); Q-118 (`enqueue_tenant_job`, `job_runs`, `max_attempts = 1`); Q-126 (body soal, galat `missing_answer_key`/`duplicate_options` dengan `details.numbers`); Q-128 (`exam_questions` ikut soal baru); Q-135 (import ke paket terkunci ditolak `package_locked`); Q-004 (kode v1.4.0 belum terbaca, jadi aturan *Mirip* v1.x tidak diketahui)
- Pertanyaan: (1) Sinkron atau job? PRD 9 meminta `202` + `job_id` untuk import, tetapi QB-09 dan F1-06.1 meminta respons 409 `duplicates` dan cek-simpan dalam satu transaksi. (2) Apa definisi *Sama persis* dan *Mirip*, dan dibandingkan dengan apa (soal paket yang ada, sesama isi file, atau keduanya)? (3) Bentuk body (apakah `format` hanya informasi), bentuk `details` 409 `duplicates`, dan bentuk respons sukses? (4) Batas jumlah soal dan ukuran body per import? (5) Galat validasi per soal: nama field dan nomor soal? (6) Izin: katalog tidak punya `questions:edit`. (7) Audit per soal atau satu entri per import? (8) Boleh merujuk wacana (`passage_id`)?
- Dampak bila salah: dialog duplikat F1-15.3 dibangun di atas respons yang berubah; soal kembar masuk paket atau soal sah ditolak sebagai *Mirip*; import besar menahan kunci paket terlalu lama atau ditolak; impor bersamaan menghasilkan dua salinan (melanggar PRD 6.4).
- Opsi yang terlihat:
  - (a) Pra-cek sinkron, simpan oleh job.
    - **Body** `{format: "docx"|"xlsx", duplicate_mode: ""|"skip"|"all", questions: [<body soal Q-126>, …]}`. `format` hanya dicatat di `job_runs`. Header `Idempotency-Key` wajib. Body JSON ≤ 10 MiB, 1–500 soal. Nomor soal = posisi di `questions`, mulai 1.
    - **Izin**: seperti membuat soal, yaitu `questions:create` pada tenant, lalu `questions:update` pada paket (ABAC-02). `questions:edit` di PRD 9 dibaca sebagai pasangan ini.
    - **Urutan galat di request**:
      1. `forbidden` / `not_found`;
      2. validasi semua soal. Galat field dijawab `validation_failed` dengan `questions[i].<field>` (i mulai 0, seperti `options[0].content` di Q-126). Tanpa galat field, soal tanpa kunci → `missing_answer_key`, lalu opsi kembar → `duplicate_options`, keduanya dengan `details.numbers` (nomor soal di file);
      3. `package_locked`;
      4. `duplicate_mode = ""` dan ada duplikat → 409 `duplicates`.
    - Bila lolos, body disimpan ke object storage kategori `imports`, `job_runs` dibuat, dan `enqueue_tenant_job('import_questions')` dipanggil. Respons `202 {job_id}`.
    - **Job** (`max_attempts = 1`) dalam satu transaksi:
      1. validasi ulang;
      2. kunci baris paket `FOR UPDATE` lewat `guard_package` (`package_locked` bila sudah terkunci);
      3. cek duplikat ulang terhadap isi paket saat itu;
      4. simpan.
      - `""`: ada duplikat baru → gagal dengan galat `duplicates`, tanpa soal tersimpan.
      - `skip`: duplikat dilewati.
      - `all`: semua disimpan.
      - Hasil di `job_runs`: `total`, `created` (soal tersimpan), `failed` (dilewati), dan `errors` berisi daftar duplikat. Objek di storage dihapus.
      - Karena kunci per paket, dua impor bersamaan file yang sama dengan `""`/`skip` menghasilkan tepat satu salinan. Dengan `all`, pengguna sengaja meminta semuanya.
    - **Duplikat** dibandingkan dengan soal paket yang belum dihapus dan dengan soal sebelumnya di file yang sama. Teks dinormalkan dengan `duplicate_key`.
      - *Sama persis*: tipe sama, konten sama, dan multiset opsi/pernyataan/pasangan beserta kunci sama.
      - *Mirip*: konten sama setelah tanda baca, markup Markdown, dan rujukan `media:` dibuang, tetapi bukan *Sama persis*.
      - Tanpa ambang kemiripan.
    - **`details` 409** berisi `duplicates: [{number, match: "exact"|"similar", existing_question_id|null, existing_number|null, file_number|null}]`, urut `number`.
    - **Lain-lain**:
      - `passage_id` boleh, harus wacana paket yang sama (Q-127).
      - Rujukan media diperiksa seperti membuat soal.
      - Audit satu `question:create` per soal tersimpan, dengan `details.import_job_id`.
      - Soal baru masuk `exam_questions` (Q-128).
  - (b) Sinkron penuh. Cek dan simpan dalam satu transaksi request dengan kunci paket. Respons `201 {created, skipped, duplicates}`, 409 `duplicates` bila `""`. Tanpa job `import_questions` dan tanpa object storage, menyimpang dari PRD 9 "import → 202". Body, batas, definisi duplikat, izin, dan galat sama dengan (a).
  - (c) Job penuh. Request hanya memvalidasi bentuk dan menjawab `202`. Duplikat baru diketahui di job dan dilaporkan di `job_runs.errors`, tanpa respons HTTP 409. Menyimpang dari PRD 7.1/QB-09 "respons 409 `duplicates`".
- Jawaban: (a) — pemilik produk, 2026-12-24.

## Q-137 · ANSWERED · 2026-12-24
- Tugas: F1-06.3; memengaruhi F1-15.3 (UI import soal)
- Dokumen: PRD QB-13 ("Import Excel soal", v0.3.0, tanpa rincian), PRD 9 (`format: docx/xlsx`, diparse di browser), PRD 5.1 (server memvalidasi ulang hasil parse), FE §2 (DOCX: JSZip + `DOMParser`; tidak ada pustaka Excel untuk browser), FE §18 (hanya DOCX), Q-004 (kode v1.x tidak terbaca), Q-136 (body `bulk`)
- Pertanyaan: (1) Bagaimana tata letak berkas Excel soal: lembar, judul kolom, cara menulis tipe soal, opsi, kunci (termasuk PG Kompleks), pernyataan B/S Majemuk, pasangan Menjodohkan, bobot, pembahasan, dan wacana? Template v1.x tidak terdokumentasi, dan kodenya tidak terbaca (Q-004). (2) Pustaka apa untuk membaca `.xlsx` di browser? FE §2 tidak mencantumkannya, sedangkan `calamine` hanya di server. (3) Apakah lingkup F1-06.3 hanya modul parser (tanpa UI, karena UI import ada di F1-15.3) dan validasi server yang sudah ada di F1-06.1?
- Dampak bila salah: berkas guru dari v1.x tidak terbaca atau terbaca keliru (kunci salah masuk ujian); template harus diganti setelah guru memakainya; dependensi baru tanpa ADR.
- Opsi yang terlihat:
  - (a) Template baru yang sederhana, dibaca dengan JSZip + `DOMParser` yang sudah ada di stack (`.xlsx` adalah ZIP berisi XML), tanpa dependensi baru.
    - **Lembar** pertama, baris 1 = judul kolom (huruf besar/kecil dan spasi di tepi diabaikan); satu baris = satu soal; baris kosong dilewati; nomor soal = urutan baris soal mulai 1.
    - **Kolom**: `tipe` (`PG`, `PGK`, `BS`, `BSM`, `JODOH`, `URAIAN`, atau nilai `type` API), `soal`, `opsi_a` … `opsi_j`, `kunci`, `bobot`, `pembahasan`.
    - **Kunci**: PG dan BS satu huruf (`A`); PGK huruf dipisah koma (`A,C`); BS memakai `opsi_a`/`opsi_b` (kosong → `Benar`/`Salah`).
    - **BSM**: tiap `opsi_x` satu pernyataan, `kunci` urutan `B`/`S` dipisah koma (`B,S,B`).
    - **JODOH**: tiap `opsi_x` berisi `kiri = kanan`; `kunci` kosong.
    - **URAIAN**: hanya `soal`, `bobot`, `pembahasan`.
    - Sel dibaca sebagai teks biasa (shared string, inline string, angka); format sel, gambar, dan rumus tidak didukung; wacana tidak didukung lewat Excel.
    - Galat parse per baris (tipe tidak dikenal, huruf kunci di luar opsi) ditampilkan di browser sebelum mengirim; validasi akhir tetap di server (F1-06.1).
    - Lingkup: modul `features/question-bank/xlsx-import/` beserta tes Vitest dan berkas template sintetis; UI ada di F1-15.3.
  - (b) Seperti (a), tetapi memakai pustaka Excel untuk browser (misalnya SheetJS atau ExcelJS). Butuh ADR dependensi baru dan menambah ukuran bundle area admin.
  - (c) Tunggu Q-004: porting persis template dan parser Excel v1.x.
- Jawaban: (a) — pemilik produk, 2026-12-24.

## Q-138 · ANSWERED · 2026-12-24
- Tugas: F1-15.1; memengaruhi halaman admin lain yang memakai pola tabel MST-10
- Dokumen: PRD MST-10 ("Pilih Banyak dan aksi massal"), PRD 9 (aksi massal mengembalikan `{processed, skipped: [{id, reason}]}`; daftar rute massal tidak memuat data master), FE §16 (`DataTable`, `BulkSelectControls`, `SelectAllButton`, `ConfirmDialog`), FE §17 (dialog aksi massal dengan konfirmasi kedua, hasil `processed`/`skipped`), FE §4 (tidak ada rute halaman data master)
- Pertanyaan: (1) Aksi massal apa untuk tabel tahun ajaran, kelas, mapel, jenis ujian, sesi, dan ruang, dan lewat endpoint apa? API data master hanya punya `GET` daftar, `POST`, `PATCH`, dan `DELETE` per item; tidak ada endpoint massal. (2) Rute dan tata letak: satu halaman bertab atau enam halaman? (3) Daftar data master dikembalikan utuh tanpa `q`, `cursor`, atau `limit`. Apakah pencarian dan jumlah baris 10/25/50/100/Semua dikerjakan di browser?
- Dampak bila salah: endpoint massal dikarang tanpa kontrak; penghapusan massal tanpa laporan per item; struktur navigasi admin berubah setelah halaman lain dibangun.
- Opsi yang terlihat:
  - (a) Tanpa endpoint baru.
    - **Rute**: satu halaman `/admin/master` dengan enam tab (tab tersimpan di URL `?tab=`). Menu *Data Master* tampil untuk `master:view`; tombol tambah, edit, hapus, dan Pilih Banyak hanya untuk `master:manage`.
    - **Tabel**: pencarian dan jumlah baris 10/25/50/100/Semua di browser atas daftar utuh dari server.
    - **Aksi massal**: satu aksi, *Hapus terpilih*.
      - Dialog berisi daftar item terpilih, pencarian, dan jumlah, lalu konfirmasi kedua (FE §17).
      - Browser memanggil `DELETE` per item secara berurutan.
      - Hasil ditampilkan seperti PRD 9: `processed` dan `skipped` beserta alasannya. Alasan = kode galat server per item, misalnya `conflict` bila masih dipakai.
    - **Form**: tambah dan edit lewat dialog react-hook-form + zod; galat 422 dipetakan ke field. Field mengikuti body API masing-masing (tahun ajaran beserta aksi jadikan aktif, kelas, mapel/jenis ujian berkode, sesi/ruang).
  - (b) Seperti (a), tetapi dengan endpoint hapus massal per entitas yang mengembalikan `{processed, skipped}` dalam satu permintaan. Butuh kontrak rute baru di PRD 9 lewat ADR dan pekerjaan backend.
  - (c) Pilih Banyak tanpa aksi massal dulu, sampai aksi dan endpointnya ditetapkan.
- Jawaban: (a) — pemilik produk, 2026-12-24.

## Q-139 · ANSWERED · 2026-12-24
- Tugas: F1-15.4; memengaruhi F1-15.x lain yang memakai daftar agama tenant
- Dokumen: PRD EXM-01, EXM-02, EXM-05, EXM-06, EXM-08; PRD 9 (`GET/PUT /admin/settings` direncanakan, belum ada); FE §16 (`SettingCard`, `SearchableSelect`, `ClassGroupPicker`), FE §4 (tidak ada rute halaman ujian); API `/api/v1/admin/exams` (F1-08.1, F1-08.2) dan `GET /admin/question-packages` (saringan hanya `q`, `cursor`, `limit`)
- Pertanyaan: (1) *Peserta Khusus Agama* (EXM-08) memakai daftar agama dari pengaturan tenant, tetapi belum ada endpoint untuk membacanya (`tenant_settings.religions`). Bagaimana form memilih agama? (2) Rute dan tata letak: daftar ujian, lalu form dua tab sebagai halaman penuh atau dialog? (3) KKM tercantum di EXM-01 dan sebagai kartu di EXM-02, padahal `SettingCard` berbentuk ikon + sakelar. Bagaimana kartu KKM? (4) Mapel dan jenis ujian wajib sama dengan paket, tetapi daftar paket tidak bisa disaring menurut mapel atau jenis ujian di server. Bagaimana memilih paket?
- Dampak bila salah: daftar agama dikarang di frontend dan berbeda dari daftar tenant; navigasi admin berubah setelah halaman lain dibangun; galat 422 berulang karena paket tidak cocok dengan mapel.
- Opsi yang terlihat:
  - (a) Tanpa endpoint baru.
    - **Agama**: pilihan *Semua agama* / *Khusus agama*; bila khusus, isian teks bebas. Server menormalkan ejaan dan menolak agama di luar daftar tenant; galat 422 tampil di field. Diganti pilihan dari daftar tenant setelah `GET /admin/settings` ada (tindak lanjut tugas pengaturan).
    - **Rute**: `/admin/exams` (daftar: judul, mapel, jenis ujian, durasi, jumlah soal, token; cursor dari server; hapus dengan `ConfirmDialog`), `/admin/exams/new`, dan `/admin/exams/:id` (form halaman penuh, dua tab di `?tab=`). Menu *Ujian* untuk `exams:view`; tambah untuk `exams:create`, simpan perubahan untuk `exams:update`, hapus untuk `exams:delete`.
    - **Tab *Info & Penilaian***: judul, mapel, jenis ujian, paket, durasi; lalu lima `SettingCard`: KKM (isian angka 0–100 di tempat sakelar), Acak Soal, Acak Opsi, Tampil Nilai, Tampil Token (`hide_token` dibalik). 5/3/2 kolom menurut lebar layar; keterangan sebagai tooltip dan `aria-describedby`.
    - **Paket**: semua paket diambil sekali (mode Semua) lalu disaring di browser menurut mapel dan jenis ujian yang dipilih; mengganti mapel/jenis ujian mengosongkan paket yang tidak cocok.
    - **Tab *Jadwal & Peserta***: jendela waktu per sesi (sesi dari data master, tambah/hapus baris), kelas peserta dikelompokkan per tingkat (`grade_level`) dengan Pilih Semua / Batalkan Pilihan, agama, dan Potong Waktu Keterlambatan. Galat 422 di tab lain ditandai pada judul tab.
    - **Edit**: token ditampilkan, dengan pilihan *Buat token baru* (`regenerate_token`).
  - (b) Seperti (a), tetapi agama menunggu endpoint pengaturan: form tidak menampilkan agama (ujian baru = semua agama; nilai ujian lama dipertahankan saat disimpan).
  - (c) Tambah endpoint baca daftar agama lebih dulu (kontrak baru lewat ADR, pekerjaan backend), lalu form memakai pilihan tetap.
- Jawaban: (a) — pemilik produk, 2026-12-24.

## Q-140 · ANSWERED · 2026-12-25
- Tugas: F1-15.5
- Dokumen: PRD 3.3 (cakupan `tenant`, `exam`, `exam_session`, `exam_room`, `class`, `subject`), PRD 3.4 (prasyarat `exam_room`/`exam_session`); BE §9.3; Q-061 (`prerequisite_scope`); Q-096 (F0-28: `POST /admin/access/assignments` hanya `scope.type = tenant`, jenis lain 422 `scope` `invalid` "sampai tugas pembuat tabel rujukannya"); Q-108 (cakupan selain `tenant` dibuat bersama data master F1); Q-129 (prasyarat `exam`/`exam_session`/`exam_room` di `AssignRole`, 404 `exam`, sudah ditegakkan store); `ScopeResponse` (`type`, `exam_id`, `session_slot_id`, `room_id`, `class_id`, `subject_id`)
- Pertanyaan: (1) Bagaimana bentuk `scope` di body `POST /admin/access/assignments` untuk cakupan selain `tenant`? (2) Apa jawaban server bila `class_id`/`subject_id` tidak ada atau sudah dihapus, atau bila ID rujukan yang wajib kosong atau berlebih? (3) Bagaimana daftar penugasan menampilkan rujukan cakupan, yang kini hanya UUID: nama dari server atau dicocokkan di browser? (4) Dari mana UI mengisi pemilih ujian, sesi, ruang, kelas, dan mapel?
- Dampak bila salah: klien dan server berbeda bentuk body sehingga penugasan bercakupan gagal dibuat; kode galat yang ditebak memutus pesan galat di UI; daftar penugasan tidak terbaca admin bila hanya UUID.
- Opsi yang terlihat:
  - (a) Tanpa endpoint baru.
    - **Body.** `scope` mengikuti bentuk `ScopeResponse`: `{"type": "exam", "exam_id": …}`, `exam_session` (+`session_slot_id`), `exam_room` (+`room_id`), `class` (+`class_id`), `subject` (+`subject_id`). ID yang wajib kosong atau bukan UUID → 422 `validation_failed` (`scope.<kolom>`: `required`/`invalid`); ID yang tidak relevan untuk jenisnya → 422 (`scope.<kolom>`: `invalid`).
    - **Rujukan.** Ujian tidak ada atau terhapus tetap 404 `exam` (Q-129). Kelas atau mapel tidak ada atau terhapus → 404 `class` / `subject`, mengikuti pola `exam`. Sesi atau ruang yang tidak dipakai ujian (termasuk yang tidak ada) tetap `constraint_violation` `prerequisite_scope`.
    - **Daftar.** Respons tidak berubah; UI mencocokkan UUID dengan daftar ujian, kelas, mapel, sesi, dan ruang yang sudah dimuatnya, dan menampilkan UUID bila tidak ditemukan (misalnya sudah dihapus).
    - **Pemilih.** Dialog Tetapkan Peran memilih jenis cakupan, lalu: ujian dari `GET /admin/exams`; sesi dari `session_windows` ujian terpilih; ruang dari `GET /admin/rooms` (server yang menilai ruang "dipakai ujian", galatnya `prerequisite_scope` ditampilkan di field ruang); kelas dari `GET /admin/classes`; mapel dari `GET /admin/subjects`. Jenis cakupan yang daftarnya tidak dapat dimuat (tanpa izin lihat) dinonaktifkan dengan keterangan.
    - Kecocokan izin peran dengan cakupan tidak dicek saat penugasan (seperti F0): resolusi BE §9.3 hanya memakai grant yang cakupannya mencakup sumber daya.
  - (b) Seperti (a), tetapi respons penugasan ditambah label rujukan (`exam_title`, `class_code`, dst.); mengubah kontrak respons, lewat ADR.
  - (c) Seperti (a), tetapi kelas atau mapel yang tidak ada → 422 `validation_failed` (`scope.class_id`/`scope.subject_id`: `invalid`), bukan 404.
- Jawaban: (a) — pemilik produk, 2026-12-25.

## Q-141 · ANSWERED · 2026-12-25
- Tugas: S-06
- Dokumen: TASKLIST.md §2 (S-06), ARCHITECTURE-BACKEND.md §19.2, §20 (V-07), PRD §4.3, PLT-07
- Pertanyaan: (1) Di mana sertifikat diuji? Kriteria lulus meminta sertifikat terbit untuk `*.goschool.id`, `*.ezyverse.id`, dan 1 domain kustom. Itu butuh host publik dengan port 80/443, kendali DNS kedua domain, dan (untuk sertifikat wildcard lewat DNS-01) token API penyedia DNS. Tidak ada satu pun yang tertulis. (2) Dari mana HyperNGX ("Nginx Proxy Manager internal") diperoleh: repo, image, atau dokumentasinya? (3) TLS on-demand perlu pemeriksaan "domain ini boleh diberi sertifikat?" (Caddy: `on_demand_tls.ask`) agar orang tidak bisa memicu penerbitan untuk domain sembarang. Endpoint ini tidak ada di BE.
- Dampak bila salah: tanpa host publik dan DNS, penerbitan sertifikat sungguhan tidak bisa dibuktikan; tanpa HyperNGX, perbandingan hanya satu kandidat; pemeriksaan domain yang ditebak bisa membuka penyalahgunaan kuota ACME atau memakai kontrak yang belum disetujui.
- Opsi yang terlihat:
  - (a) Spike lokal dulu, sertifikat sungguhan di tugas infrastruktur produksi.
    - **ACME tiruan.** Docker Compose dengan Pebble (server ACME uji dari Let's Encrypt) dan `pebble-challtestsrv` sebagai DNS. `*.goschool.id`, `*.ezyverse.id`, dan `cbt.sekolah-uji.sch.id` diarahkan ke proxy di DNS tiruan itu. Diuji: penerbitan on-demand per host (HTTP-01/TLS-ALPN-01), wildcard lewat DNS-01, penolakan host yang tidak terdaftar, perpanjangan, dan WebSocket 1 jam lewat proxy ke `ezcbt-api` dev.
    - **Pemeriksaan domain.** Prototipe kecil di `spikes/S-06/` yang membaca `tenant_domains` (subdomain, atau domain kustom dengan `verified_at` terisi). Bentuk endpoint produksinya hanya diusulkan di ADR, bukan dibuat.
    - **HyperNGX.** Bila tidak tersedia, dibandingkan dengan Nginx Proxy Manager publik sebagai pengganti terdekat, dan ADR mencatat bahwa HyperNGX belum diuji.
    - Langkah verifikasi dengan Let's Encrypt sungguhan ditulis di ADR sebagai checklist untuk tugas infrastruktur F4.
  - (b) Pemilik produk menyediakan host publik uji, akses DNS (token API penyedia DNS lewat variabel lingkungan, tidak di repositori), dan satu domain kustom uji. Spike memakai Let's Encrypt staging lalu produksi.
  - (c) (a) sekarang; (b) dijalankan sebelum ADR diubah ke `Accepted`.
- Jawaban: (c) — pemilik produk, 2026-12-25. HyperNGX tidak disebutkan lokasinya; perbandingan memakai Nginx Proxy Manager publik.

## Q-142 · ANSWERED · 2026-12-25
- Tugas: F1-03.1; memengaruhi F1-03.2 (import) dan F1-15.2 (halaman guru/staf)
- Dokumen: Q-109 (a) (`/admin/system-users`, `users:view`/`users:manage`); PRD MST-08 ("Guru dan staf: CRUD"); PRD SET-05 ("proteksi hapus akun sendiri, admin utama, dan admin aktif terakhir; halaman tetap terbuka walau ada data akun tidak lengkap"); PRD 8 (`staff_profiles` tanpa rincian kolom); PRD 3.3 (`users:manage` sensitif, boleh masuk peran kustom; `access:manage` terkunci); PRD 3.4; PRD 10.2 (tanpa password bawaan); Q-037 (`users.role`), Q-061 (daftar `details.constraint`), Q-062 ("penonaktifan akun dicek F1-03"), Q-102 (password acak sekali tampil), Q-108, Q-114, Q-125 (`owner_name` menyusul F1-03.1)
- Pertanyaan: (1) Kolom `staff_profiles` selain nama? (2) Aturan username dan password staf: diketik, dibuat server, atau keduanya, dan apakah tampil di respons? (3) Peran apa yang bisa dipilih saat akun dibuat, dan bolehkah diubah lewat rute ini? (4) Bolehkah pemegang `users:manage` tanpa `access:manage` membuat akun Admin Sekolah atau mengganti password Admin Sekolah? (5) Bagaimana "admin utama" dikenali? (6) Apa arti hapus, dan kode apa untuk ketiga proteksi SET-05? (7) Bagaimana akun tanpa `staff_profiles` (misalnya admin pertama) ditampilkan? (8) Urutan, pencarian, dan filter daftar?
- Dampak bila salah: peran kustom dengan `users:manage` dapat membuat atau mengambil alih akun Admin Sekolah, sehingga izin terkunci `access:manage` bisa didapat lewat jalan belakang; sekolah kehilangan admin terakhirnya; password tampil atau tercatat di tempat yang salah; kolom profil yang keliru butuh migrasi setelah data guru diimport.
- Opsi yang terlihat:
  - (a) Aturan ketat, profil minimal.
    - **Profil.** `staff_profiles`: `user_id` (satu-satu, FK komposit ke `users`), `name` (wajib, dipangkas, 1–100 karakter), `created_at`, `updated_at`, `deleted_at`. NIP dan kontak tidak disimpan karena tidak diminta dokumen; bisa ditambah kemudian.
    - **Username.** Aturan siswa (Q-114): 3–50 karakter `A–Z a–z 0–9 . _ -`, unik terhadap semua akun tanpa membedakan huruf besar/kecil, tidak dapat diubah.
    - **Password.** Opsional di body. Bila kosong, server membuat password acak dengan pembuat yang sama seperti admin pertama (Q-102). Bila diketik, 8–64 karakter. Password buatan server tampil sekali di respons `POST`/`PATCH`; password yang diketik tidak dikembalikan. Hanya hash argon2id yang disimpan (tanpa salinan terenkripsi seperti Kartu Login). Mengganti password mencabut semua sesi akun itu.
    - **Peran.** `role` wajib saat dibuat, salah satu dari enam peran staf sistem. Akun, profil, dan penugasan bercakupan `tenant` dibuat dalam satu transaksi dan tunduk SSD serta kardinalitas. Setelah itu peran diubah lewat Kontrol Akses, bukan rute ini.
    - **Cegah naik hak.** Tanpa `access:manage`, pemegang `users:manage` tidak dapat membuat akun `admin_sekolah`, dan tidak dapat mengubah, menonaktifkan, atau menghapus akun yang memegang peran `is_locked` (`admin_sekolah`, `operator`) → 403 `forbidden`.
    - **Hapus dan nonaktif.** Hapus = soft delete profil, akun `inactive`, sesi dicabut, username tetap terpakai (seperti Q-114). Nonaktif lewat `PATCH { "is_active": false }`.
    - **Proteksi.** Berlaku untuk hapus dan nonaktif → 409 `constraint_violation`: akun sendiri `self_account`, admin utama `primary_admin` (dua kode baru, menambah Q-061), admin aktif terakhir `cardinality_min_active`. Admin utama = akun yang dibuat saat provisioning, ditandai kolom baru `users.is_primary`; untuk tenant yang sudah ada, `admin_sekolah` tertua.
    - **Data tidak lengkap.** Akun staf tanpa profil tetap tampil dengan `name: null`; `PATCH name` membuat profilnya.
    - **Daftar.** Urut nama lalu username, akun tanpa nama di akhir; `?cursor=&limit=` (1–100, bawaan 25); `q` mencari nama atau username; filter `role` dan `is_active`. Dapat dipakai pemilih pengguna Kontrol Akses (Q-108).
    - **Paket soal.** Respons paket ditambah `owner_name` (nullable), sesuai Q-125.
  - (b) Seperti (a), ditambah `nip` opsional (18 digit, unik per tenant) dan `phone` opsional di profil.
  - (c) Seperti (a), tetapi peran juga bisa diubah lewat `PATCH role` di rute ini, dengan pemeriksaan yang sama.
- Jawaban: (a) — pemilik produk, 2026-12-25.

## Q-143 · ANSWERED · 2026-12-25
- Tugas: F1-03.2; memengaruhi F1-15.2 (UI import guru/staf)
- Dokumen: Q-109 (a) (`POST /admin/system-users/import`, `users:manage`); PRD MST-08 ("import Excel dengan upsert", tanpa kolom); PRD 3.4 (batasan dicek ulang saat import pengguna massal); PRD 9 (`Idempotency-Key`, `202` + `job_id`); BE §12 (daftar job on-demand tanpa import staf); Q-115 dan Q-118 (import siswa: format, batas, job, laporan baris); Q-142 (a) (aturan akun staf: password buatan server tampil sekali, peran hanya diubah lewat Kontrol Akses, pencegahan naik hak); Q-004 (format v1.6 belum terbaca)
- Pertanyaan: (1) Kolom berkas dan mana yang wajib? (2) Password kosong untuk akun baru: import berjalan sebagai job, sehingga password buatan server tidak punya respons untuk "tampil sekali" (Q-142). (3) Peran di berkas berbeda dari peran akun yang sudah ada: diubah, diabaikan, atau ditolak? (4) Pengimpor tanpa `access:manage` mengirim baris Admin Sekolah atau baris akun berperan terkunci: seluruh berkas ditolak atau barisnya saja, dan kapan izin itu dicek (job tidak punya sesi pengguna)? (5) Kode alasan per baris selain yang ada di Q-115? (6) Nama jenis job?
- Dampak bila salah: guru punya akun yang tidak bisa dimasuki atau password tersimpan di laporan job; import mengubah peran atau mengambil alih akun admin lewat jalan belakang; kolom yang keliru membuat berkas sekolah harus disusun ulang.
- Opsi yang terlihat:
  - (a) Seperti import siswa, password wajib untuk akun baru.
    - **Format dan batas.** Sama dengan Q-115: `.xlsx`, sheet pertama, baris 1 header, 5 MB, 5.000 baris, transaksi per baris. Kolom `username`, `nama` wajib; `peran` dan `password` wajib untuk akun baru, opsional untuk akun yang sudah ada. `peran` berisi kode (`guru`) atau nama peran sistem ("Guru"), tanpa membedakan huruf besar/kecil.
    - **Password.** Aturan Q-142 (8–64 karakter). Kosong pada akun baru → `required`. Kosong pada akun yang sudah ada → tidak diubah. Bila diisi, password diganti dan semua sesi akun itu dicabut. Tidak ada password di laporan, audit, atau log; berkas dihapus setelah job berakhir.
    - **Akun yang sudah ada.** Dicocokkan lewat username tanpa membedakan huruf besar/kecil. Nama (dan password bila diisi) diperbarui; status aktif tidak diubah. `peran` kosong atau sama dengan peran akun → lanjut; berbeda → baris ditolak `role_change_not_allowed`, karena peran hanya diubah lewat Kontrol Akses (Q-142).
    - **Cegah naik hak.** `access:manage` diperiksa saat berkas diunggah dan hasilnya disimpan di payload job. Tanpa izin itu, baris yang membuat akun `admin_sekolah` atau mengubah akun pemegang peran `is_locked` ditolak `forbidden`; baris lain tetap disimpan.
    - **Kode baris lain.** `role_conflict` (username milik siswa), `taken` (username milik akun staf terhapus), `duplicate_in_file`, `required`, `invalid`, dan `constraint_violation` dengan `constraint` dari pemeriksaan RBAC (SSD, `cardinality_max_active`).
    - **Job dan audit.** Jenis job `import_staff`, `max_attempts = 1`. Audit `user:create`/`user:update` per baris dengan `details.import_job_id`.
  - (b) Seperti (a), tetapi password kosong pada akun baru diterima: server membuat password acak yang tidak ditampilkan, dan admin menggantinya satu per satu lewat `PATCH` sebelum guru bisa masuk.
  - (c) Seperti (a), tetapi `peran` yang berbeda mengganti penugasan peran akun, dengan pemeriksaan batasan yang sama. Mengubah keputusan Q-142 tentang peran.
- Jawaban: (a) — pemilik produk, 2026-12-25.

## Q-144 · ANSWERED · 2026-12-26
- Tugas: F1-15.2
- Dokumen: PRD MST-01, MST-02, MST-03, MST-05 ("sesi/ruang baru bisa diketik; nilai lama yang tak ada di master tetap tampil"), MST-08, MST-10 (aksi massal), SET-05, AUTH-10; FE §10 (event `job_progress` tidak tercantum), §16, §17; Q-109 (halaman `/admin/system-users`), Q-114, Q-115, Q-121, Q-138 (pola tabel dan aksi massal), Q-139 (agama tanpa endpoint), Q-142, Q-143
- Pertanyaan: (1) `StudentResponse` hanya memuat `class_id`, `session_slot_id`, `room_id`. Kelas, sesi, atau ruang yang sudah dihapus dari master tetap dirujuk siswa, tetapi namanya tidak bisa diketahui browser. Dari mana nama nilai lama itu? (2) Aksi massal apa untuk siswa dan untuk guru/staf? (3) Sesi/ruang baru yang diketik di form siswa: kapan dibuat, dan bagaimana kapasitasnya? (4) Bagaimana form siswa memilih agama tanpa endpoint daftar agama? (5) Bagaimana halaman mengikuti job import: event `job_progress` atau membaca `GET /jobs/{id}` berkala, dan tiap berapa detik? (6) Apakah unggah ZIP foto (MST-03) termasuk tugas ini? Tidak ada tugas lain untuk halamannya. (7) Apakah berkas contoh Excel disediakan?
- Dampak bila salah: siswa tampil dengan UUID atau kolom kosong; ribuan akun dinonaktifkan atau dihapus lewat aksi yang tidak diminta; sesi/ruang ganda di master; admin menutup halaman tanpa tahu baris mana yang gagal.
- Opsi yang terlihat:
  - (a) Lengkap, dengan tiga field baca baru di API siswa.
    - **Nilai lama.** `StudentResponse` ditambah `class_code`, `session_slot_name`, dan `room_name` (dua terakhir nullable), termasuk untuk master yang sudah dihapus. Form menampilkan nilai lama dengan keterangan *tidak ada di data master*, dan hanya mengirim field yang diubah sehingga nilai lama tidak ditolak.
    - **Rute.** `/admin/students` (menu *Siswa*, `master:view`; ubah dengan `master:manage`) dan `/admin/system-users` (menu *Guru & Staf*, `users:view`; ubah dengan `users:manage`).
    - **Tabel.** Pencarian, saringan (siswa: kelas, sesi, ruang; staf: peran, status), dan cursor dari server; jumlah baris 10/25/50/100/Semua, *Semua* mengambil halaman berisi 100 berurutan.
    - **Aksi massal.** *Nonaktifkan*, *Aktifkan*, dan *Hapus* terpilih di kedua halaman, dengan pola Q-138: dialog berisi daftar terpilih, konfirmasi kedua, `PATCH`/`DELETE` per item berurutan, lalu hasil `processed`/`skipped` beserta alasannya.
    - **Form siswa.** Kelas dari master. Sesi dan ruang dapat diketik (*Gunakan "…"*); yang baru dibuat saat form disimpan, lewat `POST` master tanpa kapasitas, sebelum siswanya disimpan. Agama isian teks bebas seperti Q-139; galat 422 tampil di field. Password hanya saat membuat, kosong = dibuat server dan tidak ditampilkan (Q-114); penggantiannya bagian AUTH-10.
    - **Form staf.** Username dan peran hanya saat membuat; pilihan Admin Sekolah hanya untuk pemegang `access:manage`. Password buatan server tampil sekali dengan tombol salin. Hapus dan nonaktif dimatikan untuk admin utama dan akun sendiri; akun tanpa nama tetap tampil.
    - **Import.** Dialog *Import Excel* di kedua halaman dan *Import foto (ZIP)* di halaman siswa. Dialog memuat daftar kolom beserta aturannya, tanpa berkas contoh. `GET /jobs/{id}` dibaca tiap 2 detik sampai job berakhir; hasil berupa jumlah dibuat/diperbarui/gagal dan tabel galat (baris atau nama berkas, kolom, alasan). Menutup dialog tidak menghentikan job, dan hasilnya bisa dibuka lagi selama halaman belum ditinggalkan.
  - (b) Seperti (a), tetapi tanpa perubahan API: nilai lama tampil sebagai *Tidak ada di data master* tanpa nama aslinya.
  - (c) Seperti (a), tetapi aksi massal hanya *Hapus* dan import foto ZIP dipisah ke tugas baru.
- Jawaban: (a) — pemilik produk, 2026-12-26.

## Q-145 · ANSWERED · 2026-12-26
- Tugas: F1-12.1; memengaruhi F1-12.2 (submit dan penilaian), F1-13.2 (halaman pengerjaan, ragu-ragu), F1-13.3 (antrean offline), F2-02 (detail jawaban), migrasi data v1.x
- Dokumen: PRD STU-03, STU-05, EXM-10, ABAC-03, 8 (`answers` unik per peserta dan soal, `version` monoton, partisi bulanan), 9 (`PUT …/answers/:qid`, `POST …/answers/sync`); BE §7.2 (`time_over`, `invalid_transition`, `stale_write`), §10.4 (kolom partisi `created_at`), §13.3 (SQL memakai `started_at_partition`; maksimal 200 jawaban, satu transaksi), §16 (metrik); FE §11.3; Q-132 (a) (bentuk jawaban menjodohkan, `version` di `/paper`, jawaban tersimpan di `/state`)
- Pertanyaan: (1) Bentuk JSON `value` per tipe soal, selain menjodohkan yang sudah ditetapkan Q-132? (2) Apakah siswa boleh mengosongkan jawaban, dan berapa batas panjang uraian? (3) Apakah tanda ragu-ragu disimpan di server? v1.6 menyimpannya dan menampilkannya di Live Monitoring, sedangkan dokumen v2 tidak menyebut tempatnya. (4) Bila satu jawaban dalam kiriman sync tidak sah, apakah seluruh kiriman ditolak atau hanya jawaban itu? (5) Isi respons kedua endpoint? (6) Nama kolom partisi: `created_at` (§10.4) atau `started_at_partition` (§13.3)?
- Dampak bila salah: satu jawaban rusak menahan seluruh antrean offline sehingga jawaban lain hilang; penilaian F1-12.2 membaca bentuk yang keliru; tanda ragu-ragu hilang saat pindah perangkat; partisi bulan baru tidak dibuat, karena `ensure_monthly_partitions` hanya mengenali kolom `created_at`.
- Opsi yang terlihat:
  - (a)
    - **`value`** disimpan `jsonb` persis seperti dikirim, dengan ID dari `/paper`:
      - `multiple_choice`, `true_false`: `"option_id"`.
      - `complex_multiple_choice`: `["option_id", …]` tanpa duplikat.
      - `multiple_true_false`: `{"statement_id": true|false}`; pernyataan yang belum dijawab tidak disertakan.
      - `matching`: `{"left_id": right_index}` (Q-132); diterjemahkan lewat `pair_ids` saat penilaian.
      - `essay`: string, maksimal 50.000 karakter (sama dengan batas teks soal).
      - `null` = jawaban dikosongkan; barisnya tetap ada dan versinya naik.
    - **Ragu-ragu disimpan**: field `doubtful` (boolean, bawaan `false`) ikut di setiap kiriman dan memakai versi yang sama dengan jawabannya. Soal boleh ditandai ragu-ragu tanpa jawaban (`value: null`).
    - **Tabel `answers`**: `tenant_id`, `participant_id`, `question_id`, `created_at` (= `exam_participants.started_at`, kolom partisi), `value`, `doubtful`, `version bigint > 0`, `updated_at`. PK `(tenant_id, participant_id, question_id, created_at)`; FK ke `participant_question_orders`; RLS tenant; app `SELECT`, `INSERT`, `UPDATE`.
    - **`PUT /student/exams/{id}/answers/{qid}`** (izin `answers:save`): body `{version, value, doubtful}`. Respons 200 `{applied, version}`, `version` = versi yang kini tersimpan di server. Versi sama atau lebih lama → `applied: false`.
    - **Galat**: bukan peserta → 404 `exam`; status bukan `berlangsung` → 409 `invalid_transition` dengan `details.status`; di luar batas simpan → 409 `time_over`; soal tidak ada di paper peserta → 404 `question`; bentuk `value` salah → 422 `validation_failed`. Waktu yang dipakai adalah saat kiriman tiba di server, seperti v1.6.
    - **`POST /student/exams/{id}/answers/sync`**: body `{answers: [{question_id, version, value, doubtful}]}`, 1–200 item. Status dan batas waktu diperiksa sekali untuk seluruh kiriman. Item yang tidak sah dilewati, sisanya disimpan dalam satu transaksi. Respons 200 `{results: [{question_id, applied, version, error}]}`, `error` = `not_found`, `validation_failed`, atau `null`; `version` = `null` bila `error` terisi. Galat server membatalkan seluruh transaksi.
    - **Batas body** 2 MB per request, sama dengan v1.6.
    - **`/paper`** menambah `version` per soal (0 bila belum ada jawaban). **`/state`** menambah `answers: [{question_id, version, value, doubtful}]` saat `berlangsung` atau `diblokir`; status lain daftar kosong.
    - **Metrik**: `answer_save_duration_seconds` dan `answer_stale_writes_total` diisi. Event `participant_progress` tidak dikirim; itu bagian F2-01.
  - (b) Seperti (a), tetapi ragu-ragu hanya disimpan di perangkat siswa: tanpa `doubtful` di API dan tabel, hilang saat pindah perangkat, dan tidak tampil di Live Monitoring.
  - (c) Seperti (a), tetapi satu item sync yang tidak sah menolak seluruh kiriman dengan 422 dan nomor itemnya; klien harus membuang item itu lalu mengirim ulang.
- Jawaban: (a) — pemilik produk, 2026-12-26.

## Q-146 · ANSWERED · 2026-12-27
- Tugas: F1-12.2; memengaruhi F1-13.3 (submit dari antrean offline), F2-03, F2-04, F2-06 (paksa kumpul, kumpul otomatis, buka kembali), F3-01 (daftar nilai), F3-02 (koreksi esai), F3-04 (hitung ulang), migrasi data v1.x
- Dokumen: PRD 9 (`POST /student/exams/:id/submit`; `Idempotency-Key` wajib pada submit), RES-01, 02, 03, STU-12 (nilai hanya tampil bila *Tampil Nilai* aktif), EXM-10, ABAC-03, 7.3 (`participant_status`); PRD 8 (tidak menyebut kolom nilai akhir di tabel mana pun); PRD migrasi ("nilai akhir dihitung ulang di v2.0 sama persis dengan nilai v1.6"); BE §13.2, §13.3, §13.4; Q-115 (kunci idempoten 24 jam), Q-130, Q-132, Q-145; kode v1.6 `usecase/exam_scoring.go` dan `SubmitExam` (commit `bddbeec`)
- Pertanyaan: (1) Di mana nilai akhir disimpan, dan dengan ketelitian berapa? (2) Apa isi respons submit, dan di mana lagi siswa melihat nilainya? (3) Bagaimana `Idempotency-Key` bekerja, dan apa yang terjadi bila ujian sudah `selesai` dengan kunci lain? (4) Apa galat submit di luar batas waktu? (5) Bagaimana nilai ujian yang esainya belum dikoreksi? (6) Soal mana yang dihitung?
- Dampak bila salah: nilai siswa hilang, salah, atau tampil padahal disembunyikan; kiriman ulang dari antrean offline ditolak atau mengumpulkan ujian yang baru dibuka kembali; nilai hasil migrasi tidak sama dengan v1.6.
- Opsi yang terlihat:
  - (a)
    - **Penyimpanan**: kolom baru `exam_participants.final_score double precision` (0–100, tanpa pembulatan, sama dengan v1.6; pembulatan hanya di tampilan). Hanya boleh terisi saat `selesai` (CHECK), sehingga Buka Kembali mengosongkannya bersama `finished_at`. Status, jejak, dan nilai ditulis dalam satu transaksi.
    - **`POST /student/exams/{id}/submit`** (izin `exams:submit`): header `Idempotency-Key` (UUID) wajib, tanpa body. Jawaban yang belum terkirim harus dikirim klien lewat `sync` sebelum submit. Respons 200 `{participant_id, status, finished_at, final_score, server_now}`; `final_score` = `null` bila *Tampil Nilai* mati.
    - **`GET /student/exams`** menambah `final_score` per ujian, `null` kecuali `selesai` dan *Tampil Nilai* aktif, seperti kartu ujian v1.6.
    - **Idempoten**: memakai tabel `idempotency_keys` (24 jam, Q-115). Kunci diperiksa sesudah baris peserta terkunci dan sebelum status. Kunci dan ujian yang sama → respons pertama diulang tanpa mengubah apa pun, juga bila ujian sudah dibuka kembali. Kunci yang sama untuk ujian lain → 409 `idempotency_conflict`. Sudah `selesai` dengan kunci lain → 409 `invalid_transition` dengan `details.status`.
    - **Galat lain**: bukan peserta → 404 `exam`; `terjadwal` atau `diblokir` → 409 `invalid_transition`; lewat dari 15 menit sesudah jendela berakhir, atau sebelum jendela mulai → 409 `time_over`. Submit tetap diterima sesudah tenggat peserta selama masih dalam batas itu.
    - **Aturan skor** diporting dari v1.6 dan ditulis di ADR-0006. Nilai akhir = jumlah skor ÷ jumlah bobot × 100:
      - PG dan Benar/Salah: bobot penuh bila benar.
      - PG Kompleks: bobot × (benar dipilih − salah dipilih) ÷ jumlah kunci, minimal 0.
      - B/S Majemuk: bobot × pernyataan yang benar ÷ jumlah pernyataan.
      - Menjodohkan: bobot × pasangan yang benar ÷ jumlah pasangan. Yang dibandingkan adalah teks sisi kanan, sehingga dua sisi kanan berisi sama saling menggantikan.
      - Soal yang tidak dijawab bernilai 0, dan bobotnya tetap dihitung.
    - **Esai yang belum dikoreksi** dihitung 0 dengan bobot tetap masuk pembagi, seperti v1.6. Nilai siswa tampil lebih rendah sampai guru mengoreksi (F3-02); sekolah dapat mematikan *Tampil Nilai* selama itu.
    - **Soal yang dihitung** = soal di paper peserta. Soal yang dihapus sesudah peserta mulai tidak dihitung, termasuk bobotnya, sama seperti di `/paper`.
    - **Kegagalan membaca data** → galat, transaksi dibatalkan, status tetap `berlangsung`, dan kunci yang sama dapat dikirim ulang.
    - **Event** `participant_status` ke staf ujian sesudah commit, seperti `start`. Tanpa audit baru; jejak ada di `participant_status_history`.
  - (b) Seperti (a), tetapi `final_score` untuk siswa tetap `null` selama ada esai yang belum dikoreksi. Nilai tetap disimpan dan terlihat staf. Berbeda dari v1.6.
  - (c) Seperti (a), tetapi submit pada ujian yang sudah `selesai` dengan kunci lain dibalas 200 berisi hasil yang tersimpan, bukan 409. Berbeda dari v1.6.
- Jawaban: (a) — pemilik produk, 2026-12-27.

## Q-147 · ANSWERED · 2026-12-28
- Tugas: F1-05.5; memengaruhi F1-13.2 (halaman pengerjaan), F1-13.4 (prefetch gambar), F1-15.3 (editor dan pratinjau soal), F1-06.2 (parser DOCX), F3-02 (koreksi esai), migrasi data v1.x
- Dokumen: FE §2 (KaTeX dan "renderer Markdown internal (porting v1.x)"; paket di luar tabel memerlukan ADR), FE §3, §4 (`/exam` < 250 KB gzip), §11.4, §16 (`MarkdownRenderer`); BE §14 (konten menyimpan `media_id`, bukan URL mentah); Q-127 (a) (URL video eksternal tidak didukung); kriteria penerimaan "aturan render tidak berubah dari v1.x"; kode v1.6 `components/common/MarkdownRenderer.tsx` (commit `bddbeec`)
- Pertanyaan: (1) Renderer v1.6 dibangun di atas `react-markdown`, `remark-math`, `rehype-katex`, dan `@tailwindcss/typography`, yang tidak ada di FE §2. Bolehkah dipakai? (2) v1.6 menampilkan gambar, audio, dan video dari URL mana pun, sedangkan BE §14 hanya mengenal `media_id`. Apa yang tampil untuk URL luar? (3) v1.6 mengenali audio dan video dari ekstensi URL, sedangkan `media:{id}` tidak berekstensi. Bagaimana jenisnya dikenali?
- Dampak bila salah: rumus atau format soal lama tampil berbeda; halaman ujian melewati anggaran 250 KB dan lambat dibuka di HP siswa; perangkat siswa menghubungi server luar saat ujian, dan gambarnya hilang saat offline.
- Fakta terukur (2026-12-27): `/exam` sekarang 219,7 KB gzip; keempat paket renderer dan KaTeX menambah sekitar 127 KB (KaTeX saja 82 KB). `remark-math` dan `rehype-katex` membawa KaTeX 0.16 yang terkena GHSA-238p-pmpm-9mq7 (*low*), sehingga `pnpm audit` di CI gagal; dengan override ke KaTeX 0.19.3 audit bersih, dan pada 9 contoh rumus teks serta MathML-nya sama persis dengan 0.16 (hanya nama kelas CSS yang berbeda).
- Opsi yang terlihat:
  - (a)
    - **Paket**: `react-markdown` 10, `remark-math` 6, `rehype-katex` 7, dan `@tailwindcss/typography` (semuanya MIT, sama dengan v1.6), dicatat di ADR-0015. Override pnpm memaksa satu versi KaTeX (0.19).
    - **Ukuran**: renderer dimuat sebagai chunk terpisah, sehingga JS awal `/exam` tetap di bawah 250 KB. Chunk dan font KaTeX ikut precache PWA agar rumus tampil saat offline.
    - **Aturan render** sama dengan v1.6: Markdown dasar, rumus `$…$` dan `$$…$$`, tag `<img>`, `<audio>`, dan `<video>` diubah menjadi media, HTML lain tampil sebagai teks, dan tabel Markdown tidak didukung.
    - **Media**: hanya `media:{id}` yang ada di peta `media` dari server yang dimuat. URL lain dan media yang tidak ditemukan menampilkan kotak "Media tidak tersedia", tanpa permintaan ke server luar. Tautan teks biasa tetap dapat dibuka di tab baru seperti v1.6.
    - **Jenis media**: dari awalan teks alternatif seperti yang ditulis editor v1.6, yaitu `![Audio: judul](media:…)` dan `![Video: judul|lebar](media:…)`; selain itu gambar. Migrasi v1.x menambahkan awalan itu saat menulis ulang tautan berekstensi audio atau video, dan melaporkan soal yang memakai URL luar.
  - (b) Sama dengan (a), tetapi gambar, audio, dan video dari `https://` tetap dimuat seperti v1.6. Soal lama ber-URL luar tetap tampil, tetapi perangkat siswa menghubungi server luar dan medianya tidak tersedia saat offline.
  - (c) Sama dengan (a), tetapi tanpa paket baru selain KaTeX: parser Markdown ditulis sendiri. Ukurannya lebih kecil (perkiraan 85 KB), tetapi kesamaan dengan v1.6 tidak terjamin dan kodenya harus dirawat sendiri.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-148 · ANSWERED · 2026-12-28
- Tugas: F1-05.5; memengaruhi F1-13.2 (halaman pengerjaan), F1-15.3 (editor soal dan wacana)
- Dokumen: FE §15 (WCAG 2.2 AA), FE §20 dan AGENT.md §8 ("MUST NOT: menonaktifkan lint ... untuk meloloskan PR"); PRD QB-05, QB-06 (audio dan video soal; berkas takarir tidak disebut, dan jenis berkasnya tidak termasuk yang boleh diunggah)
- Pertanyaan: Aturan lint `jsx-a11y/media-has-caption` mewajibkan takarir (subtitle) pada setiap `<audio>` dan `<video>`. Sistem belum punya cara mengunggah atau menyimpan takarir. Bolehkah aturan ini dikecualikan untuk pemutar soal?
- Dampak bila salah: siswa tunarungu tidak dapat mengikuti soal audio atau video bila guru tidak menulis teksnya; tanpa keputusan, `pnpm lint` dan CI gagal sehingga F1-05.5 tidak dapat diserahkan.
- Opsi yang terlihat:
  - (a) Pengecualian hanya untuk satu aturan itu di satu berkas, `shared/lib/markdown/media-view.tsx`, dengan alasan tertulis di `eslint.config.js`. Aturan lain dan berkas lain tidak berubah. Guru dapat menulis transkrip di teks wacana, sama seperti v1.6. Takarir dicatat sebagai keterbatasan WCAG 1.2.2 dan dapat menjadi tugas tersendiri.
  - (b) Dukung takarir sekarang: berkas `.vtt` dapat diunggah dan dikaitkan ke media. Ini mengubah PRD QB-06, tabel media, API upload, dan editor, sehingga F1-05.5, F1-13.2, dan F1-15.3 menunggu.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-149 · ANSWERED · 2026-12-28
- Tugas: F1-13.2 (termasuk STU-12 atas keputusan pemilik produk, 2026-12-28); memengaruhi F1-13.3 (antrean offline), F1-13.4 (zoom), F1-14.2 (anti-cheat klien), F2 (Tambah Waktu)
- Dokumen: PRD STU-03 (panel nomor soal, ragu-ragu dengan keyboard, timer, jam, foto siswa, label tipe soal), STU-05, STU-12, STU-14; FE §11.1 (konfirmasi selesai → halaman hasil), §11.2, §11.3; Q-132, Q-133, Q-145, Q-146; kode v1.6 `pages/student/ExamWorkspace.tsx` (commit `bddbeec`)
- Pertanyaan: (1) Tidak ada respons untuk siswa yang memuat nama dan foto siswa. Dari mana halaman ujian mengambilnya? (2) PRD tidak menyebut syarat menekan *Selesai*. v1.6 menolak pengumpulan bila masih ada soal kosong atau ragu-ragu. Apakah tetap begitu? (3) Bagaimana jawaban disimpan sebelum antrean offline F1-13.3 ada? (4) Apa isi halaman hasil?
- Dampak bila salah: siswa tidak dapat mengumpulkan ujian atau mengumpulkan tanpa sengaja; jawaban hilang saat koneksi putus; pengawas tidak dapat mencocokkan wajah siswa; nilai tampil padahal belum final.
- Opsi yang terlihat:
  - (a)
    - **Foto dan nama**: `GET …/paper` menambah `student: {name, photo_url}`. `photo_url` bertanda tangan seperti media paper (berlaku sampai tenggat + 60 menit), `null` bila siswa belum punya foto; halaman menampilkan inisial.
    - **Selesai**: sama dengan v1.6. Tombol *Selesai* ada di soal terakhir. Bila masih ada soal kosong atau ragu-ragu, dialog menyebut jumlahnya dan *Ya, Kumpulkan* nonaktif. Saat waktu habis, ujian dikumpulkan otomatis apa pun isinya. Aturan v1.6 "tombol aktif setelah ¼, ½, atau ¾ waktu" tidak ada di PRD, jadi tidak dibuat.
    - **Simpan**: setiap perubahan langsung dikirim lewat `PUT …/answers/{qid}`, berurutan per soal dan berversi; uraian dikirim 1 detik setelah berhenti mengetik dan saat pindah soal. Kiriman gagal diulang tiap 10 detik dan saat koneksi pulih, dengan status "belum tersimpan" di layar dan peringatan bila halaman ditutup. Sebelum submit, semua jawaban yang tersisa dikirim lewat `sync`. Jawaban yang belum terkirim hilang bila halaman dimuat ulang; F1-13.3 menutupnya dengan Dexie.
    - **Keyboard**: sama dengan v1.6. ← dan → pindah soal, A–E memilih opsi, ragu-ragu lewat Tab lalu Spasi.
    - **Waktu**: sisa waktu dari `deadline` dan jam server, merah pada 5 menit terakhir; jam memakai zona waktu tenant. `/state` dimuat ulang saat jendela fokus dan koneksi pulih, sehingga perubahan tenggat, blokir, atau pengumpulan oleh pengawas terbaca. Diblokir → kembali ke daftar ujian.
    - **Hasil** di `/exam/{id}/hasil`: judul, keterangan sudah dikumpulkan, dan nilai dua desimal (misalnya 66,67) bila server mengirimnya; selain itu "Nilai tidak ditampilkan. Tanyakan kepada guru." Keterangan bahwa nilai dapat berubah setelah uraian dikoreksi selalu tampil bersama nilai. Kartu di tab *Selesai* juga menampilkan nilai.
  - (b) Seperti (a), tetapi siswa boleh mengumpulkan walaupun masih ada soal kosong atau ragu-ragu, setelah peringatan yang menyebut jumlahnya.
  - (c) Seperti (a), tetapi F1-13.2 menunggu dan digabung dengan F1-13.3, sehingga jawaban langsung disimpan di Dexie sejak awal. PR lebih besar.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-150 · ANSWERED · 2026-12-28
- Tugas: F1-13.3
- Dokumen: PRD STU-06, 10.5; FE §8 (access token hanya di memori), §11.3 (tabel Dexie, "Database dihapus setelah submit dikonfirmasi server"); Q-149 a
- Pertanyaan: Dokumen menetapkan antrean di Dexie, tetapi tidak menjawab: (1) apa yang terjadi bila halaman dimuat ulang saat offline; (2) apa yang dilihat siswa setelah menekan *Selesai* saat offline; (3) kapan jawaban dihapus dari komputer yang dipakai bersama; (4) jawaban mana yang dipakai bila perangkat lama masih menyimpan jawaban setelah siswa pindah perangkat.
- Dampak bila salah: jawaban hilang setelah halaman dimuat ulang; siswa mengira ujian sudah terkumpul padahal belum; jawaban terbaca pengguna lain; jawaban baru tertimpa jawaban lama.
- Opsi yang terlihat:
  - (a)
    - **Muat ulang saat offline**: jawaban tetap tersimpan di perangkat dan terkirim setelah siswa masuk dan membuka ujian lagi saat online. Soal tidak dapat dibuka saat offline, karena sesi login hanya ada di memori.
    - **Selesai saat offline**: pengumpulan disimpan di perangkat, jawaban terkunci selama menunggu, dan pengumpulan dikirim otomatis begitu online, juga setelah halaman dimuat ulang.
    - **Komputer bersama**: data terpisah per siswa, dan dihapus setelah ujian dikumpulkan atau tidak lagi berlangsung.
    - **Pindah perangkat**: jawaban dengan versi lebih tinggi di server yang dipakai.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-151 · ANSWERED · 2026-12-28
- Tugas: F1-13.3; memengaruhi F0-11 (pencabutan sesi), F2 (Keluarkan)
- Dokumen: PRD STU-06 ("perangkat yang dikeluarkan mengirim dulu (maks. 3 detik)"); FE §8; BE §8.3 ("Extractor `Principal` memeriksa kunci itu"); Q-091 a
- Pertanyaan: Server mencabut sesi lebih dulu, baru mengirim `force_logout`. Kiriman jawaban terakhir dari perangkat itu selalu ditolak 401 `session_revoked`. v1.6 tidak memeriksa pencabutan di setiap request, sehingga kiriman itu diterima. Bagaimana jawaban terakhir tetap tersimpan?
- Dampak bila salah: siswa yang pindah perangkat kehilangan jawaban yang belum terkirim; atau sesi yang sudah dicabut masih dapat dipakai untuk hal lain.
- Opsi yang terlihat:
  - (a) Server masih menerima simpan jawaban, dan hanya itu, selama 5 detik sesudah sesi dicabut dengan `force_logout`. Akses lain langsung ditolak. Aturan versi mencegah jawaban lama menimpa yang baru. Dicatat sebagai ADR karena mengubah BE §8.3.
  - (b) Server tidak berubah. Jawaban tertinggal di perangkat lama dan baru terkirim bila siswa masuk lagi di sana.
  - (c) Pencabutan sesi ditunda 3 detik setelah `force_logout`. Lebih sederhana, tetapi semua akses sesi lama masih terbuka selama itu.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-152 · ANSWERED · 2026-12-28
- Tugas: F1-14.2; memengaruhi F2-03 (buka blokir)
- Dokumen: PRD AC-01, AC-02, AC-04, AC-05; FE §11.5, §11.7; Q-133 a (daftar ujian tanpa polling berkala); Q-134 a (jenis pelanggaran dan indikasi)
- Pertanyaan: Kapan perangkat siswa mencatat satu pelanggaran? Dokumen menyebut sinyalnya, tetapi tidak menjawab: (1) satu kali pindah tab memicu `blur` dan `visibilitychange` sekaligus, dihitung satu atau dua; (2) apa yang tampil bila browser menolak layar penuh, misalnya setelah halaman dimuat ulang atau di iPhone; (3) pintasan keyboard dan klik kanan, yang di v1.6 ditahan dan sebagian dihitung strike, tetapi tidak ada di daftar jenis Q-134; (4) bagaimana siswa di daftar ujian tahu blokirnya sudah dibuka, karena event `participant_status` hanya dikirim ke staf.
- Fakta v1.6: pindah tab hanya dihitung dari `blur`, jadi satu strike. `visibilitychange` sengaja tidak dipakai agar layar yang padam sendiri tidak dihitung. Ctrl+C/V/X/P/S, F12, dan PrintScreen dihitung strike; klik kanan hanya ditahan.
- Dampak bila salah: dengan batas bawaan 5, siswa terblokir setelah 3 kali pindah tab, bukan 5; siswa iPhone tidak dapat mengerjakan ujian; atau siswa menunggu di daftar ujian padahal blokirnya sudah dibuka.
- Opsi yang terlihat:
  - (a)
    - **Hitungan**: satu kepergian = satu pelanggaran. Sinyal yang datang dalam 1 detik digabung dengan jenis paling spesifik: `tab_hidden`, lalu `fullscreen_exit`, lalu `window_blur`. Pelanggaran berikutnya baru dihitung setelah siswa kembali ke halaman ujian.
    - **Layar penuh**: diminta saat siswa menekan *Mulai Ujian*. Setelah halaman dimuat ulang, soal tertutup sampai siswa menekan *Lanjutkan Ujian*; ini bukan pelanggaran. Browser tanpa layar penuh (iPhone) dan Safe Exam Browser tidak dimintai layar penuh, tetapi pindah tab dan jendela tetap dideteksi.
    - **Pintasan dan klik kanan**: salin, tempel, potong, cetak, simpan, alat pengembang, dan klik kanan ditahan tanpa strike.
    - **Diblokir**: jawaban yang tertunda dikirim sebelum laporan pelanggaran, lalu siswa keluar ke daftar ujian. Selama ada ujian diblokir, daftar itu dimuat ulang tiap 15 detik.
    - **Ekstensi pemalsu fokus**: pemberitahuan yang dapat ditutup, seperti v1.6, dan satu indikasi per temuan setiap kali halaman dimuat.
  - (b) Seperti (a), tetapi setiap sinyal dihitung sendiri, persis FE §11.5. Satu kali pindah tab menjadi dua pelanggaran.
  - (c) Seperti (a), tetapi pintasan terlarang tetap dihitung strike seperti v1.6. Butuh jenis pelanggaran baru di server, migrasi, dan ADR.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-153 · ANSWERED · 2026-12-28
- Tugas: F1-13.4
- Dokumen: PRD STU-07 ("Prefetch gambar **dan media** soal ke Cache API saat ujian dimulai") berbeda dengan FE §11.4 ("Audio/video **tidak** di-prefetch penuh"); PRD STU-08, STU-09, QB-06 (media sampai 100 MB); FE §11.6; Q-150 a (penghapusan data di perangkat)
- Pertanyaan: (1) Apakah audio dan video ikut diunduh saat ujian dimulai, seperti bunyi PRD, atau hanya gambar, seperti FE §11.4? (2) Wacana ditampilkan di atas kartu soal. Apakah wacana ikut membesar? (3) FE §11.6 menahan zoom browser "di dalam kartu soal saja". Apakah `Ctrl` + `+`/`-`/`0` juga berlaku saat fokus siswa ada di luar kartu, misalnya setelah menekan *Berikutnya*? (4) v1.6 membatasi pemutaran audio soal 3 kali, dihitung di browser saja, dan hitungannya kembali nol setelah halaman dimuat ulang. Batas ini tidak ada di PRD. Apakah dipertahankan?
- Dampak bila salah: satu kelas mengunduh video sampai 100 MB per siswa pada saat yang sama, sehingga jaringan sekolah penuh tepat saat ujian dimulai; atau soal listening tidak dapat diputar saat koneksi putus. Siswa yang butuh huruf besar tidak dapat membaca wacana. Siswa memutar audio lebih sering daripada yang diizinkan guru.
- Fakta v1.6: wacana ada di dalam kartu soal, jadi ikut membesar. `Ctrl` + `+`/`-`/`0` dan `Ctrl` + scroll berlaku di seluruh halaman.
- Opsi yang terlihat:
  - (a)
    - **Unduhan awal**: hanya gambar (soal, opsi, wacana), sesuai FE §11.4. Audio dan video dimuat saat diputar, sehingga butuh koneksi. Bila koneksi putus, pemutar menampilkan pesan dan dapat dicoba lagi tanpa memuat ulang halaman.
    - **Penyimpanan**: gambar dihapus dari perangkat bersama data ujian lain (Q-150 a).
    - **Zoom**: kartu soal dan wacana membesar bersama, seperti v1.6. Tajuk, timer, dan panel nomor tidak berubah.
    - **Ctrl + `+`/`-`/`0`** berlaku di seluruh halaman pengerjaan, seperti v1.6. `Ctrl` + scroll dan cubit hanya ditahan di atas soal dan wacana, sesuai FE §11.6.
    - **Batas putar audio** tidak dibawa. Batas yang dapat dilewati dengan memuat ulang halaman tidak menegakkan apa pun; bila dibutuhkan, dibuat sebagai fitur tersendiri dengan hitungan di server.
  - (b) Seperti (a), tetapi audio juga diunduh saat ujian dimulai agar soal listening tetap berjalan saat koneksi putus. Video tetap tidak diunduh. Unduhan awal bertambah sebesar seluruh audio di paket soal, dan perlu ADR karena berbeda dari FE §11.4.
  - (c) Seperti (a), tetapi batas putar audio 3 kali seperti v1.6 dipertahankan di browser, dengan kelemahan yang sama.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-154 · ANSWERED · 2026-12-28
- Tugas: F1-15.3
- Dokumen: PRD QB-04 (toolbar format, tempel gambar, "pratinjau mengambang", LaTeX), QB-05, QB-11, QB-12, QB-15 (berbagi paket, P1); PRD 3.3 dan katalog izin (Guru tidak punya `users:view`); Q-125 a (`PUT /admin/question-packages/{id}/shares` menerima `user_id`), Q-135 a (paket terkunci), Q-136 a dan Q-137 a (UI import Excel ada di F1-15.3); F1-05.5 ("Aturan render tidak berubah dari v1.x")
- Pertanyaan: (1) Berbagi paket butuh daftar guru penerima, tetapi satu-satunya daftar staf (`GET /admin/system-users`) digerbang `users:view`, yang tidak dimiliki Guru. Apakah UI berbagi masuk tugas ini, dan lewat endpoint apa Guru memilih penerima? (2) Apakah toolbar memuat garis bawah? (3) "Pratinjau mengambang" itu dialog yang menutup editor, seperti v1.6, atau panel yang tetap terlihat saat mengetik? (4) Apa yang tampil di paket yang terkunci atau yang hanya dibagikan kepada pengguna?
- Fakta v1.6: tombol garis bawah menyisipkan `<u>…</u>`, tetapi renderer tidak menafsirkan HTML, sehingga siswa melihat tulisan `<u>` apa adanya. Pratinjau soal adalah dialog. Lebar gambar dipilih setelah unggah: 200, 400, 600 piksel, penuh, atau 50–1200 piksel. Setelah soal baru disimpan, form dikosongkan, sedangkan tipe dan wacana tetap terpilih.
- Dampak bila salah: endpoint daftar guru yang dikarang membuka data staf kepada peran yang tidak berhak; siswa melihat tag mentah di soal; guru baru tahu paketnya terkunci setelah selesai mengetik soal.
- Opsi yang terlihat:
  - (a)
    - **Lingkup**: daftar paket (cari, buat, ubah nama, salin, hapus), daftar soal dengan filter, badge, dan banner, editor enam tipe soal, wacana, dan import Excel beserta dialog duplikat. Import DOCX (F1-06.2), export (F1-07.1), dan draft offline (QB-16) tetap di tugasnya sendiri.
    - **Berbagi**: UI-nya ditunda ke tugas tersendiri yang juga menambah endpoint daftar penerima untuk Guru. Paket yang sudah dibagikan tetap tampil di daftar penerimanya.
    - **Toolbar**: tebal, miring, subjudul, kutipan, daftar poin, daftar nomor, rumus LaTeX, gambar, audio, dan video, seperti v1.6 tanpa garis bawah.
    - **Gambar**: tempel (`Ctrl+V`), seret, atau pilih berkas; langsung terunggah dan tersisip, lalu lebarnya dapat diubah dengan pilihan v1.6.
    - **Pratinjau**: panel mengambang yang tidak menghalangi editor dan ikut berubah saat mengetik; dapat ditutup. Di layar sempit menjadi dialog.
    - **Terkunci atau hanya dibagikan**: soal dan wacana hanya dapat dilihat; tombol ubah tidak tampil. Paket terkunci menampilkan alasan dan tombol *Salin Paket*.
  - (b) Seperti (a), ditambah UI berbagi sekarang: endpoint baru berisi ID dan nama guru aktif tenant untuk pemegang `questions:update`. Butuh ADR karena menambah kontrak API di luar PRD 9.
  - (c) Seperti (a), ditambah garis bawah yang benar-benar tampil: renderer menerima `<u>` saja. Butuh ADR karena mengubah aturan render v1.x.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-155 · ANSWERED · 2026-12-28
- Tugas: F1-06.2; memengaruhi F1-07.1 (export DOCX round-trip), QB-14 (tindak lanjut parser)
- Dokumen: kriteria F1-06.2 ("Aturan pengenalan format tidak berubah dari v1.x"); PRD QB-07 (soal tanpa kunci ditolak saat import dengan nomor soal), QB-08 (soal bernomor, tabel di dalam soal, B/S Majemuk); FE §2 dan §18 (JSZip + `DOMParser`; gambar diunggah lewat `POST /admin/media`); Q-004 a, Q-126 a, Q-136 a, Q-147 a (tabel Markdown tidak dirender), Q-154 a (UI import DOCX ada di tugas ini); kode v1.6 `frontend/src/utils/docxQuestionParser.ts` (commit `bddbeec`)
- Pertanyaan: (1) Parser v1.6 membuang atau membalik sebagian isi dokumen tanpa peringatan (lihat fakta). Apakah "tidak berubah" berarti cacat ini ikut dibawa? (2) v1.6 memakai pustaka `mammoth`, bukan JSZip + `DOMParser` seperti di FE §18. Mana yang dipakai? (3) Apa yang terjadi pada bagian yang tidak dikenali sebagai soal, yang di v1.6 dilewati tanpa pemberitahuan?
- Fakta v1.6, dari menjalankan parsernya pada dokumen sintetis:
  - **Kunci salah:** Benar/Salah dengan opsi `A. Benar`, `B. Salah`, dan `Kunci: B` tersimpan dengan kunci *Benar*. Benar/Salah tanpa kunci menjadi *Salah*. B/S Majemuk tanpa kunci menjadi *Benar* semua.
  - **Isi hilang:** gambar di baris opsi dan di baris nomor soal dibuang; opsi yang hanya berisi gambar menjadi teks "Pilihan A". Pangkat dan indeks hilang ("10²" menjadi "102"). Rumus dari menu Equation Word hilang.
  - **Teks berubah:** kata "soal", "pertanyaan", dan "stimulus" dihapus dari baris nomor soal ("Soal dua" menjadi "dua"). Judul ringkasan "KUNCI JAWABAN" menjadi opsi tambahan di soal terakhir.
  - **Tabel di dalam soal:** setiap sel menjadi paragraf sendiri, sehingga susunan barisnya hilang.
  - **Penomoran otomatis Word:** soal yang nomornya dibuat Word, bukan diketik, tidak terbaca sama sekali (0 soal).
  - **Dilewati diam-diam:** soal pilihan ganda dengan satu opsi, dan uraian bernomor tanpa pembahasan.
- Dampak bila salah: siswa dinilai dengan kunci yang terbalik; guru tidak tahu ada soal, gambar, atau pangkat yang hilang; atau sebaliknya, berkas yang selama ini terbaca di v1.x tidak lagi terbaca.
- Opsi yang terlihat:
  - (a) Aturan pengenalan diporting apa adanya, tetapi tidak ada kunci yang ditebak dan tidak ada isi yang hilang diam-diam.
    - **Tidak berubah:** penanda `[SOAL]` dan nomor soal, pola opsi, kata kunci "Kunci", "Pembahasan", dan "Tipe Soal", deteksi tipe otomatis, kunci menempel, ringkasan kunci, tabel multi-kolom, serta urutan mencoba format blok lalu tabel.
    - **Kunci:** Benar/Salah dan B/S Majemuk tanpa kunci dilaporkan dengan nomor soalnya. Bila opsi `A. Benar` dan `B. Salah` ditulis, huruf kunci menunjuk opsi itu. Tanpa opsi, `B` tetap berarti Benar dan `S` berarti Salah.
    - **Isi dipertahankan:** gambar di opsi dan di baris nomor ikut masuk; pangkat dan indeks ditulis sebagai rumus LaTeX; kata di dalam kalimat soal tidak dihapus; judul ringkasan kunci tidak menjadi opsi; label opsi F–J dikenali (batas v2 10 opsi).
    - **Tabel di dalam soal:** satu baris tabel menjadi satu baris teks dengan pemisah `|`, karena renderer tidak mendukung tabel. Opsi yang ditata di dalam tabel tetap dikenali seperti v1.6.
    - **Penomoran otomatis Word:** nomor buatan Word dibaca sebagai nomor soal hanya bila aturan v1.6 tidak menemukan satu soal pun, sehingga berkas yang sudah terbaca tidak berubah hasilnya.
    - **Dilaporkan sebelum ada yang dikirim:** rumus Equation Word dan gambar yang jenisnya ditolak server (misalnya EMF/WMF) harus diperbaiki dulu. Bagian yang tidak dikenali sebagai soal ditampilkan, lalu pengguna memilih *Impor yang Terbaca* atau *Batal*.
    - **Gambar** diunggah setelah berkas lolos pemeriksaan di browser dan sebelum soal dikirim. Lebar gambar tidak dibawa (QB-14).
    - **Tingkat Kesulitan** dibaca lalu diabaikan, karena v2 tidak punya kolomnya.
    - **Pustaka:** JSZip + `DOMParser` sesuai FE §18, tanpa dependensi baru.
    - **UI:** dialog import F1-15.3 menerima `.docx` dan `.xlsx`. Templat Word dibuat di browser dengan enam contoh yang sama seperti v1.6.
  - (b) Porting persis, termasuk cacat di atas; hanya gambar yang dialihkan ke `POST /admin/media`. Berkas lama terbaca sama seperti di v1.6, tetapi kunci terbalik dan isi yang hilang tetap terjadi, dan kunci yang ditebak melanggar QB-07.
  - (c) Seperti (a), tetapi memakai `mammoth` seperti v1.6. Pembacaan struktur Word paling dekat dengan v1.6, tetapi butuh ADR dependensi baru, menambah sekitar 137 KB gzip pada chunk import, dan pangkat, indeks, serta rumus Equation tetap perlu penanganan sendiri.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-156 · ANSWERED · 2026-12-28
- Tugas: F1-07.1; mengubah aturan baca import DOCX (F1-06.2), memengaruhi QB-14
- Dokumen: PRD QB-10 (export dalam format template import, round-trip, audio/video "sebagai tautan"); FE §18 (library `docx`, dimuat saat tombol diklik); BE §14 (URL media bertanda tangan berlaku 60 menit, tidak ada URL publik); Q-126 a (bobot per soal), Q-127 a (wacana milik paket), Q-155 a (aturan baca import); PRD 3.3 (`exports:create` sensitif dan diaudit; di katalog izin bercakupan ujian); kode v1.6 `frontend/src/utils/docxQuestionExporter.ts` (commit `bddbeec`)
- Pertanyaan: (1) Tautan audio/video menunjuk ke mana, bila URL medianya mati setelah 60 menit? (2) Format v1.6 tidak memuat bobot, dan wacana dilebur ke isi soal. Apa yang terjadi pada keduanya? (3) Sebagian isi soal terbaca salah saat diimpor lagi (lihat fakta). Bolehkah aturan import ditambah agar round-trip benar? (4) Izin apa yang dibutuhkan untuk export?
- Fakta, dari membaca format export v1.6 dengan parser F1-06.2:
  - **Daftar "A. … B. …" di dalam isi soal** menjadi opsi: soal dengan 2 opsi terbaca 4 opsi dengan dua kunci.
  - **Baris isi soal yang diawali "Soal 2 …"** menjadi awal soal baru: soal aslinya dilewati, dan opsi serta kuncinya berpindah ke soal yang keliru.
  - **Pasangan yang sisi kirinya memuat `=`** terpotong di tanda pertama: `x = 2` ↔ `dua` menjadi `x` ↔ `2 = dua`.
  - **Bobot:** tidak ada di format v1.6 karena di v1.6 bobot diatur per ujian. Bila ditulis `Bobot: 5`, barisnya kini terbaca sebagai isi soal.
  - **Audio/video:** v1.6 membiarkan teks `![Audio: …](…)` di dokumen. Teks yang sama dengan `media:{id}` terbaca kembali utuh. Server menolak soal yang merujuk media yang tidak ada di sekolah itu.
  - **Wacana:** v1.6 menulisnya di bawah `Stimulus:` pada setiap soal yang memakainya, dan saat diimpor menjadi bagian isi soal.
- Dampak bila salah: guru memakai berkas export sebagai cadangan atau untuk berbagi, lalu mendapat kunci, jumlah soal, atau bobot yang berbeda tanpa peringatan; tautan media di berkas mati setelah satu jam.
- Opsi yang terlihat:
  - (a) Format export v1.6, ditambah yang diperlukan agar isinya kembali sama.
    - **Tidak berubah dari v1.6:** blok `[SOAL n]`, judul berisi data paket, gambar tersemat (WebP diubah menjadi PNG), rumus sebagai teks LaTeX, nama berkas `Soal_<KODE>.docx`. Merek GoCBT dan Tingkat Kesulitan tidak ditulis.
    - **Audio dan video** ditulis sebagai `![Audio: judul](media:{id})`, dan teks itu bertautan ke halaman soalnya di aplikasi (perlu login). Tautannya tidak kedaluwarsa, dan medianya ikut kembali saat diimpor di sekolah yang sama.
    - **Bobot** ditulis sebagai baris `Bobot: 5` hanya bila bukan 1. Import Word mengenali baris itu.
    - **Penanda baris isi:** baris isi yang mirip penanda soal, opsi, atau kunci diberi karakter tak terlihat, begitu juga tanda `=` pemisah pasangan bila sisi kirinya memuat `=`. Import membaca baris bertanda itu sebagai isi biasa. Berkas tanpa penanda dibaca persis seperti sekarang.
    - **Wacana** seperti v1.6: ditulis di setiap soal yang memakainya, dan menjadi bagian isi soal bila diimpor lagi.
    - **Benar/Salah dengan teks opsi sendiri** (misalnya "Ya" dan "Tidak") ditulis beserta opsinya; v1.6 hanya menulis kuncinya.
    - **Soal tanpa kunci** (data lama) ditulis `Kunci Jawaban: -`, sehingga import menolaknya dengan nomor soal (QB-07).
    - **Gambar yang gagal dimuat** diganti teks seperti v1.6, dan nomor soalnya diberitahukan setelah export.
    - **Izin:** `questions:view` pada paketnya, karena browser hanya menyusun data yang sudah dapat dilihat pengguna. Tidak ada endpoint baru dan tidak dicatat di audit. `exports:create` tetap untuk hasil ujian.
    - **Tetap hilang saat diimpor lagi:** lebar gambar (QB-14) serta tebal dan miring di opsi (Q-155).
  - (b) Persis v1.6. Aturan import tidak berubah, tetapi bobot hilang dan kesalahan baca di atas tetap terjadi.
  - (c) Seperti (a), dan wacana dibuat lagi sebagai wacana saat diimpor. Import harus membuat wacana lewat `POST /admin/passages` sebelum mengirim soal, sehingga wacana bisa tersisa bila import dibatalkan atau gagal, dan duplikat wacana perlu aturan sendiri.
- Jawaban: (a) — pemilik produk, 2026-12-28.

## Q-157 · ANSWERED · 2026-12-29
- Tugas: F2-11.1; memengaruhi F2-11.2 (keputusan pengawas), F2-05.1 (panel), F2-07 (notifikasi), F2-08.1 (linimasa)
- Dokumen: PRD AUTH-04 (pindah perangkat saat `berlangsung`/`diblokir` butuh izin, "dicatat sebagai indikasi bukan strike"), AUTH-05 ("ujian siswa hari itu"), AUTH-06, 7.3 (`device_event`), 8 (`device_change_requests.kind`, `status`, `expires_at`, `used_at`; tabel `devices`); BE §8.1, §8.4 (skrip `claim`); Q-054, Q-092; v1.6 `auth_device.go`
- Pertanyaan: (1) PRD dan v1.6 meminta izin setiap kali siswa pindah perangkat saat ujian, sedangkan skrip BE §8.4 hanya bila perangkat lama masih terhubung (`presence` ada). Mana yang berlaku saat perangkat lama mati atau offline? (2) Perangkat mana yang dianggap perangkat ujian, dan apa yang melepasnya? (3) Kapan permintaan pindah perangkat dibuat? (4) Apa arti "ujian hari itu"? (5) Kolom tabel dan nilai `status` selain yang tertulis di PRD 8? (6) Isi `device_event`? (7) Apakah tiga kode galat baru masuk `login_logs`, padahal halaman login mencoba ulang tiap 5 detik?
- Dampak bila salah: siswa dapat memutus jaringan lalu melanjutkan ujian di perangkat lain tanpa diketahui pengawas; atau siswa yang perangkatnya rusak tertahan tanpa cara meminta izin; `login_logs` penuh oleh percobaan ulang; notifikasi dan panel pengawas dibangun di atas bentuk yang berubah.
- Opsi yang terlihat:
  - (a)
    - **Kapan izin diperlukan** (PRD AUTH-04, v1.6): selama peserta `berlangsung` atau `diblokir`, login dari perangkat selain perangkat ujiannya selalu butuh izin, juga saat perangkat lama offline. Di luar ujian aturannya tetap: ditolak `account_in_use` hanya selama perangkat lama terhubung. Dicatat sebagai ADR karena mengubah skrip BE §8.4.
    - **Perangkat ujian** = perangkat sesi terakhir siswa. Login ulang di perangkat yang sama selalu boleh. Keluar akun sendiri tidak melepasnya; *Keluarkan sesi lama* oleh staf (F2-11.2) melepasnya.
    - **Permintaan `device_change`** dibuat otomatis saat login pertama dari perangkat lain itu, lalu dijawab `device_approval_pending`. **`login_reset`** dibuat hanya dengan `request_reset: true`.
    - **`request_state_of`** membaca permintaan terakhir untuk peserta dan perangkat itu: menunggu → kode menunggu; disetujui dan belum lewat 15 menit → login diteruskan; ditolak → `device_request_rejected` bila `auto_retry`, selain itu boleh meminta lagi; sudah dipakai, kedaluwarsa, atau tidak ada → seperti belum pernah meminta. `auto_retry` tidak pernah membuat permintaan.
    - **Sekali pakai**: `used_at` diisi dalam transaksi yang sama dengan sesi baru.
    - **Ujian hari itu**: ujian yang diikuti siswa, belum `selesai`, dan jendela sesinya menyentuh tanggal hari ini di zona waktu tenant serta belum berakhir; bila lebih dari satu, yang mulai paling awal. Peserta yang sedang ujian memakai ujian itu.
    - **`device_change_requests`**: `id`, `tenant_id`, `exam_id`, `participant_id`, `user_id`, `kind`, `status` (`pending`, `approved`, `rejected`), `device_id`, `device_label`, `previous_device_label`, `ip`, `requested_at`, `decided_by`, `decided_at`, `reason`, `expires_at`, `used_at`; RLS tenant; paling banyak satu `pending` per peserta dan perangkat. Baris ini sekaligus menjadi catatan indikasinya di Laporan Pelanggaran. Tabel `devices` tidak dibuat; identitas perangkat sudah ada di `sessions`.
    - **`device_event`** ke `staff` dan, bila ada ujiannya, `exam:{id}:staff`: `{kind, student_id, student_name, class_name, exam_id, participant_id, device_label, previous_device_label}`; `kind` = `account_in_use`, `approval_requested`, `reset_requested`, atau `switched`. `account_in_use` paling banyak sekali per menit per siswa, seperti v1.6.
    - **`login_logs`**: ketiga kode baru dicatat. Percobaan ulang `auto_retry` yang hasilnya masih menunggu tidak dicatat.
  - (b) Seperti (a), tetapi izin hanya diperlukan selama perangkat lama masih terhubung, persis skrip BE §8.4. Siswa yang perangkatnya mati langsung bisa pindah, tetapi siswa juga bisa memutus jaringan, menunggu 45 detik, lalu pindah tanpa izin.
  - (c) Seperti (a), tetapi "ujian hari itu" hanya ujian yang jendela sesinya sedang terbuka, persis v1.6. Siswa yang tertahan sebelum ujian mulai dijawab `login_reset_unavailable`.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-158 · ANSWERED · 2026-12-29
- Tugas: F2-11.2; memengaruhi F2-05.1 (panel), F2-07.1 (lonceng), F2-08.1 (linimasa)
- Dokumen: PRD PRC-09, PRC-12, AUTH-04, AUTH-06, AUTH-07, 7.3 (`device_event`: login ditolak, minta pindah perangkat, minta reset login, pindah berhasil), 9 (`{processed, skipped: [{id, reason}]}`, `Idempotency-Key` pada aksi massal; tiga rute dengan izin kasar `exams:edit`); katalog izin (`devices:decide` bersumber daya `Participant`, `students:end_session` bersumber daya `User`); Q-092, ADR-0021; v1.6 `admin_exam_usecase.go` (`DecideDeviceRequests`)
- Pertanyaan: (1) Isi `GET /admin/exams/:id/device-requests`? (2) Isi `POST .../device-requests/decide`, dan bagaimana menyetujui permintaan yang sudah lebih dari 15 menit satu per satu, padahal v2.0 hanya punya satu rute? (3) `devices:decide` diperiksa pada peserta, tetapi siswa yang minta reset login sebelum menekan *Mulai* belum punya baris peserta; diperiksa pada apa? (4) Bagaimana layar pengawas lain tahu sebuah permintaan sudah diputuskan? Daftar `device_event` tidak memuat keputusan. (5) Apakah alasan penolakan wajib? (6) `:id` pada `end-session` itu ID siswa atau ID pengguna, dan apa jawabannya?
- Dampak bila salah: permintaan sebelum ujian dimulai tidak bisa diputuskan siapa pun; siswa yang menunggu lebih dari 15 menit tertahan tanpa jalan keluar; dua pengawas memutuskan permintaan yang sama tanpa saling tahu; panel F2-05.1 dibangun di atas bentuk yang berubah.
- Opsi yang terlihat:
  - (a) **Daftar:** semua permintaan ujian itu, yang menunggu lebih dulu, dengan `cursor` dan `limit`; tiap baris berisi `id`, `kind`, `status`, siswa (`student_id`, nama, NISN, kelas), `device_label`, `previous_device_label`, `ip`, `requested_at`, `stale` (menunggu lebih dari 15 menit), `decided_at`, nama pemutus, `reason`, `expires_at`, `used_at`. **Keputusan:** body `{ request_ids, approve, reason? }` dengan `Idempotency-Key`, jawaban `{ processed, skipped: [{ id, reason }] }` dengan `reason` `not_found`, `not_pending`, atau `stale`. Persetujuan berisi tepat satu ID boleh untuk permintaan yang sudah lewat 15 menit (seperti tombol satuan v1.6); berisi lebih dari satu ID melewatinya; penolakan tidak pernah melewatinya. **Izin:** `devices:decide` diperiksa pada ujian, sehingga berlaku juga sebelum siswa mulai; dipakai untuk kedua rute. **Event:** `device_event` jenis baru `decided`, hanya ke `exam:{id}:staff` dan tidak ke lonceng, dengan ADR. **Alasan:** opsional, dipangkas, paling banyak 200 karakter. **`end-session`:** `:id` adalah ID siswa seperti rute siswa lain, jawaban 204, berhasil juga bila siswa tidak punya sesi. Keputusan dan *Keluarkan sesi lama* tercatat di `audit_logs` dengan pelakunya.
  - (b) Seperti (a), tetapi tanpa event baru. Layar pengawas lain baru berubah saat dimuat ulang atau saat permintaan berikutnya masuk. Tanpa ADR untuk event.
  - (c) Seperti (a), tetapi alasan wajib saat menolak, agar siswa selalu tahu sebabnya. Menolak banyak permintaan sekaligus jadi lebih lambat.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-159 · ANSWERED · 2026-12-29
- Tugas: F2-01.1; memengaruhi F2-01.4 (klien staf), F2-03.3 (Buka Kembali), F2-04.2 dan F3 (tambah waktu untuk semua)
- Dokumen: PRD 7.1 (`subscribe` hanya untuk staf), 7.2 (`exam:{eid}:students` untuk semua peserta ujian itu), 7.3; BE §9.8 (langganan yang tidak lagi diizinkan diputus), §11.3 (`exam:{eid}:students` diikuti otomatis saat peserta memulai ujian, syarat peserta terdaftar); FE §10.3 (snapshot saat `seq` melompat atau setelah reconnect); Q-084, Q-088
- Pertanyaan: (1) Siswa menekan *Mulai* lewat REST di satu node, sedangkan soketnya bisa berada di node lain. Bagaimana node itu tahu harus mengikutkan soketnya, dan kanal ujian mana yang diikuti saat siswa menyambung ulang? (2) `subscribe` yang ditolak dibalas `error` (Q-088), tetapi yang berhasil belum punya balasan. Bagaimana klien tahu langganannya sudah aktif sebelum mengambil snapshot, dan bagaimana ia tahu langganannya diputus karena izinnya dicabut?
- Dampak bila salah: siswa tidak menerima tambahan waktu untuk semua; layar pengawas kehilangan event yang terbit di antara snapshot dan langganan tanpa pernah tahu, karena `seq` pertamanya belum ada; layar pengawas yang izinnya dicabut tampak hidup padahal sudah berhenti.
- Opsi yang terlihat:
  - (a) **Siswa:** setelah *Mulai* berhasil disimpan, server mengirim event antar node `exam_joined` `{ user_id, exam_id }` ke `t:{tid}:internal`, yang tidak pernah diteruskan ke klien; node pemegang soketnya mengikutkannya. Saat menyambung, siswa langsung ikut semua ujian yang sudah ia mulai dan jendela pengumpulannya masih terbuka, termasuk yang sudah dikumpulkan, agar *Buka Kembali* tidak butuh sambung ulang. Keanggotaan berakhir saat koneksi ditutup. **Staf:** langganan yang berhasil dibalas `{ "type": "subscribed", "topic", "at", "data": {} }` setelah kanalnya aktif, lalu klien mengambil snapshot; langganan yang dicabut diberi tahu dengan `error` `forbidden` untuk topik itu. Perlu ADR karena menambah satu event dan satu balasan.
  - (b) Seperti (a), tetapi tanpa balasan `subscribed`. Klien mengambil snapshot segera setelah mengirim `subscribe`; event yang terbit di celah itu bisa hilang sampai event berikutnya datang.
  - (c) Tanpa event antar node: saat menyambung, siswa ikut semua ujian yang mendaftarkannya, sudah dimulai atau belum. Lebih sederhana, tetapi berbeda dari BE §11.3 dan peserta yang didaftarkan setelah tersambung tidak ikut sampai menyambung ulang. Untuk staf sama seperti (a).
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-160 · ANSWERED · 2026-12-29
- Tugas: F2-01.3; memengaruhi F2-02.1 (daftar peserta), F2-02.3 (layar Live Monitoring)
- Dokumen: PRD PRC-01, 6.5, 7.3, 7.4; BE §11.7 (*Sudah Masuk* = presence ada dan `terjadwal`; "job ringan per ujian aktif tiap 10 detik"), §12 (job dibuat di tabel `jobs` dengan `dedupe_key`); Q-049 (`presence_status_sweep` tidak memakai `job_schedules`), Q-130 (baris `exam_participants` dibuat malas), Q-131 (isi `participant_status` memuat `participant_id`), Q-157 (`device_event` memakai `participant_id` null bila siswa belum mulai); ABAC-06 (pengawas aktif mulai 30 menit sebelum jendela sesi)
- Pertanyaan: (1) Kapan sebuah ujian dianggap aktif untuk pemeriksaan ini? Siswa biasanya masuk sebelum sesinya dibuka. (2) Siswa berstatus *Sudah Masuk* belum menekan *Mulai*, jadi umumnya belum punya baris `exam_participants` dan belum punya `participant_id`. Apa isi event-nya? (3) `job_schedules` hanya bisa per menit (Q-049). Apa yang menjalankan pemeriksaan tiap 10 detik, dan bagaimana tiga worker tidak mengirim event ganda?
- Dampak bila salah: kartu *Sudah Masuk* tetap nol tepat saat pengawas membutuhkannya, yaitu sebelum ujian dibuka; event ditolak atau tidak cocok dengan baris mana pun di layar; tabel `jobs` penuh oleh baris yang tidak pernah dibaca lagi.
- Opsi yang terlihat:
  - (a) **Ujian aktif:** ada jendela sesinya yang mulai paling lama 30 menit lagi dan belum berakhir. Angkanya sama dengan ABAC-06; setelah jendela berakhir siswa tidak bisa mulai lagi. **Isi event:** tetap `{participant_id, exam_id, student_id, status}` dengan `status` `sudah_login` atau `terjadwal`; `participant_id` null bila siswa belum punya baris, dan layar mencocokkan lewat `student_id`. **Penjadwalan:** pengatur waktu di dalam worker, tanpa tabel `jobs`. Setiap 10 detik, tiap tenant dikerjakan satu worker saja lewat kunci singkat di Dragonfly. Status terakhir yang dikirim juga disimpan di Dragonfly agar hanya perubahan yang disiarkan. Bila Dragonfly tidak tersedia, putaran itu dilewati tanpa menganggap semua siswa keluar. Perlu ADR karena menambah kunci Dragonfly dan nilai event, dan menyimpang dari BE §12 yang memakai tabel `jobs`.
  - (b) Seperti (a), tetapi ujian aktif sejak awal hari pelaksanaannya menurut zona waktu tenant ("ujian hari itu", Q-157). Siswa yang masuk pagi langsung terlihat di ujian siang, dengan beban pemeriksaan sepanjang hari.
  - (c) Seperti (a), tetapi lewat tabel `jobs`: worker membuat satu job per ujian per 10 detik dengan `dedupe_key`. Sesuai BE §12 apa adanya, tetapi menambah 6 baris per menit per ujian, dan pembersihan tabel `jobs` belum ada.
  - (d) Seperti (a), tetapi baris `exam_participants` dibuat saat siswa terdeteksi masuk, sehingga `participant_id` selalu ada. Presence jadi menulis ke PostgreSQL, yang dihindari di Q-130.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-161 · ANSWERED · 2026-12-29
- Tugas: F2-02.1; memengaruhi F2-01.2 (event progres), F2-01.4 (snapshot dan polling), F2-02.3 (layar Live Monitoring), F2-03.2 (sisa waktu setelah tambah waktu)
- Dokumen: PRD PRC-01, 7.3, 7.4, 9 (`GET /admin/exams/:id/participants`, hak `exams:view`; paginasi cursor "kecuali opsi *Semua* pada tabel kecil"); BE §13.2; FE §10.3 (endpoint ini adalah snapshot saat `seq` melompat); AC-02, AC-03; Q-130, Q-131 (siapa peserta), Q-134 (strike), Q-145 (jawaban dan ragu-ragu), ADR-0024 (*Sudah Masuk*)
- Pertanyaan: (1) Apakah daftar dikirim utuh atau per halaman dengan cursor? Status *Sudah Masuk* berasal dari presence, sehingga tidak bisa disaring di database. (2) Ringkasan menghitung siapa saat saringan aktif, dan apa kartu keenam? PRC-01 menyebut lima. (3) Siapa yang masuk daftar bila siswa pindah kelas atau akunnya dinonaktifkan di tengah ujian? (4) Apa isi tiap baris, dan bagaimana progres serta sisa waktu dihitung? (5) Apa jawabannya bila Dragonfly tidak tersedia?
- Fakta v1.6: seluruh peserta dikirim sekaligus dan disaring di browser. Enam kartunya: Total Peserta, Sudah Masuk, Belum Masuk, Sedang Ujian, Selesai, Diblokir; angkanya selalu dari seluruh peserta. Barisnya memuat nama, NISN, kelas, ruang, alamat IP, progres persen, dan jumlah pelanggaran yang belum diselesaikan.
- Dampak bila salah: angka kartu tidak cocok dengan daftarnya; event untuk siswa di luar halaman yang dimuat hilang dari layar; siswa yang sedang mengerjakan menghilang dari pantauan; layar pengawas mati bersama Dragonfly, padahal PRD 7.4 meminta polling tetap berjalan.
- Opsi yang terlihat:
  - (a) **Utuh, tanpa cursor**, dengan izin `exams:monitor` (sama dengan langganan kanalnya). **Saringan** opsional `status`, `class_id`, dan `q` (nama, NISN, atau nama pengguna). **Ringkasan** berisi `total` dan lima status, dihitung setelah saringan kelas dan pencarian tetapi sebelum saringan status, sehingga angka tiap kartu selalu sama dengan jumlah baris saat kartu itu dipilih. **Daftar** berisi peserta terdaftar ditambah siapa pun yang sudah pernah mulai. **Baris:** `student_id`, `participant_id` (null bila belum punya baris), nama, nama pengguna, NISN, kelas, ruang, sesi, `status`, `online`, `started_at`, `finished_at`, `deadline`, `answered`, `doubtful`, `question_count`, `strikes`, `focus_indicators`. **Progres** = soal yang jawabannya tidak kosong dibanding jumlah soal di paper peserta itu. **Sisa waktu** dikirim sebagai `deadline` dari `exam_time` yang sama dengan layar siswa, ditambah `server_now` di tingkat respons; `deadline` null bila tidak sedang mengerjakan. `strike_limit` juga di tingkat respons. **Dragonfly mati:** daftar tetap dikirim dengan `online` null dan `presence_available` false; siswa yang belum mulai dihitung *Belum Masuk*. Perlu ADR karena tanpa cursor dan memakai `exams:monitor`.
  - (b) Seperti (a), tetapi per halaman dengan cursor seperti daftar lain, dengan ringkasan untuk seluruh peserta. Respons lebih kecil, tetapi server tetap membaca semua presence, event untuk siswa di luar halaman tidak bisa diterapkan, dan layar harus memuat ulang untuk menjaga urutan.
  - (c) Seperti (a), tetapi tanpa saringan di server; seluruh saringan di browser seperti v1.6. Paling sederhana, tetapi menyimpang dari uraian tugas dan pemakai API lain tidak bisa menyaring.
  - (d) Seperti (a), ditambah alamat IP terakhir siswa seperti v1.6. PRD tidak memintanya, dan IP adalah data pribadi yang ikut tampil di layar pengawas.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-162 · ANSWERED · 2026-12-29
- Tugas: F2-01.2; memengaruhi F2-01.4 (klien staf dan snapshot saat `seq` melompat), F2-02.3 (layar Live Monitoring)
- Dokumen: PRD 7.3 (`participant_progress`; `progress_batch` tidak ada di katalog; setiap event membawa `seq`), 7.4 (1 event per peserta per 2 detik, `progress_batch` tiap 1 detik); BE §11.4, §11.5; FE §10.3 (`seq` melompat berarti ambil snapshot), §10.4; ADR-0007 butir 3 dan 6 (penggabungan progres belum diverifikasi); ADR-0025 (`answered`, `doubtful`)
- Pertanyaan: (1) Berapa `seq` sebuah `progress_batch`? Node menahan progres sampai 1 detik, sedangkan pelanggaran dan status di kanal yang sama diteruskan seketika dengan `seq` lebih besar. Klien melihat `seq` melompat lalu mundur, dan menurut FE §10.3 mengambil snapshot setiap kali. (2) Apa isi kedua event itu? (3) Apakah klien juga menerima `participant_progress` satuan?
- Fakta v1.6: setiap jawaban langsung disiarkan sebagai `progress_update` berisi persentase yang dihitung browser siswa. Tidak ada `seq` dan tidak ada penggabungan.
- Dampak bila salah: selama ujian berlangsung, setiap layar pengawas memuat ulang seluruh daftar peserta hampir tiap detik, persis beban yang ingin dihindari PRD 7.4; atau progres yang hilang tidak pernah diketahui.
- Opsi yang terlihat:
  - (a) **Progres di luar `seq`.** `participant_progress` diterbitkan tanpa menaikkan `seq`, dan `progress_batch` dikirim dengan `seq` `null`; klien tidak memakainya untuk mendeteksi celah. Isinya jumlah mutlak, bukan selisih: `{ exam_id, participants: [{ participant_id, student_id, answered, doubtful }] }`, dengan definisi yang sama dengan ADR-0025 dan dihitung server dari database. Dalam satu batch tiap peserta muncul sekali dengan angka terbarunya. Klien hanya menerima `progress_batch`; `participant_progress` hanya beredar antar node. Progres yang hilang karena gangguan Dragonfly dikoreksi oleh jawaban siswa itu berikutnya atau snapshot berikutnya.
  - (b) **`seq` berentang.** Progres tetap menaikkan `seq`; `progress_batch` membawa `seq` terakhir dan `from_seq`, dan batch yang tertahan dikirim lebih dulu sebelum event lain di kanal itu. Progres yang hilang terdeteksi, tetapi batas 1 batch per detik tidak lagi berlaku saat ada event lain, dan aturan `seq` di klien bertambah rumit. Isi seperti (a).
  - (c) **Kanal terpisah** `exam:{eid}:progress` dengan `seq` sendiri, dilanggani otomatis bersama `exam:{eid}:staff`. Batas 1 batch per detik terjaga dan celah terdeteksi, tetapi menambah kanal di PRD 7.2 dan dua langganan per layar. Isi seperti (a), ditambah `from_seq`.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-163 · ANSWERED · 2026-12-29
- Tugas: F2-01.4; memengaruhi F2-02.3 (layar Live Monitoring)
- Dokumen: PRD 7.4 (bila Dragonfly tidak tersedia, realtime menurun ke polling 10 detik); FE §10.3, §10.4 (polling saat WebSocket tidak tersedia lebih dari 30 detik); BE §11.2; Q-089 (kegagalan presence tidak memutus koneksi, `ping` tidak dibalas); ADR-0007, ADR-0023
- Pertanyaan: Bagaimana layar pengawas tahu bahwa Dragonfly mati, padahal WebSocket-nya sendiri masih tersambung?
- Fakta kode: `subscribe` yang baru dan gagal di Dragonfly sudah menutup koneksinya (F2-01.1). Koneksi yang sudah berlangganan sebelum gangguan tetap terbuka dan diam, tanpa pemberitahuan apa pun. Setelah Dragonfly pulih, server berlangganan ulang sendiri, tetapi event yang hilang baru diketahui klien saat event ber-`seq` berikutnya datang.
- Fakta v1.6: layar pengawas memuat ulang daftar peserta tiap 30 detik, baik WebSocket-nya tersambung maupun tidak.
- Dampak bila salah: selama gangguan, layar pengawas tampak hidup padahal berhenti; pelanggaran dan siswa yang diblokir tidak terlihat, dan indikator *Realtime terputus* tidak muncul.
- Opsi yang terlihat:
  - (a) **Server menutup koneksi yang sedang melanggani `exam:{id}:staff`** saat node kehilangan sambungan Dragonfly, dengan kode 1000 seperti `subscribe` yang gagal. Klien menyambung ulang seperti biasa. Selama Dragonfly mati, tiket tidak bisa diterbitkan, sehingga setelah 30 detik layar beralih ke polling; gangguan singkat berakhir dengan sambung ulang dan snapshot, yang juga menutup event yang hilang. Koneksi siswa dan staf lain tidak ditutup. Tanpa event atau kode baru, tetapi tugas ini ikut mengubah `crates/infrastructure` dan `crates/api`.
  - (b) **Server mengirim pemberitahuan** untuk topik itu (`error` dengan kode baru), lalu `subscribed` lagi setelah pulih. Koneksi tidak putus, tetapi menambah kode galat di BE §7.2 dan perlu ADR.
  - (c) **Hanya di klien:** selain aturan FE §10.4, layar mengambil snapshot tiap 30 detik walau tersambung, seperti v1.6. Tanpa perubahan server, tetapi indikator tidak muncul saat Dragonfly mati, angka bisa tertinggal 30 detik, dan daftar utuh terus dimuat ulang walau realtime sehat.
  - (d) **Hanya FE §10.4 apa adanya.** Paling kecil, tetapi PRD 7.4 tidak terpenuhi saat Dragonfly mati dengan WebSocket yang tetap tersambung.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-164 · ANSWERED · 2026-12-29
- Tugas: F2-02.2; memengaruhi F2-02.4 (dialog detail jawaban), F3-02 (koreksi esai)
- Dokumen: PRD PRC-02 (urutan milik peserta, status benar/salah per soal), 3.3 (pengawas dari luar sekolah "tidak dapat melihat bank soal"), 9 (hak `exams:view`), QB-02; BE §13.1, §13.4; ADR-0006 (skor sebagian), ADR-0025 (`exams:monitor`); TASKLIST F2-02.4 ("kunci hanya tampil bagi staf")
- Pertanyaan: (1) Siapa yang melihat kunci jawaban? Pengawas dan Proktor adalah staf, tetapi peran mereka sengaja tidak membuka bank soal, dan layar ini dipakai selama ujian berlangsung. (2) Apakah isi soal ikut dikirim? (3) Apa status soal yang skornya sebagian, belum dijawab, atau uraian? (4) Apa jawabannya untuk peserta yang belum mulai?
- Fakta v1.6: layar pengawas menampilkan nomor soal, huruf opsi yang dipilih, tanda ragu-ragu, dan *Benar*, *Salah*, atau *Perlu penilaian*. Isi soal dan kunci tidak ditampilkan. PG Kompleks, Benar/Salah Majemuk, dan Menjodohkan yang benar sebagian ditandai *Salah*, walaupun mendapat skor.
- Dampak bila salah: kunci jawaban tersebar ke pengawas luar saat ujian masih berjalan; atau status di layar bertentangan dengan nilai yang diterima siswa.
- Opsi yang terlihat:
  - (a) **Soal untuk semua pengawas, kunci hanya bagi yang berhak atas bank soalnya.** Izin `exams:monitor`, sama dengan daftar peserta. Respons berisi soal persis seperti paper siswa itu (urutan, opsi, wacana, gambar), jawabannya, tanda ragu-ragu, dan statusnya. **Kunci** hanya disertakan bila pemanggil juga berizin `questions:view` atas paket soal ujian itu; selain itu tidak dikirim sama sekali. Dengan peran bawaan: Operator dan Admin Sekolah melihat kunci, Pengawas dan Proktor tidak. **Status** dihitung fungsi penilaian yang sama dengan submit: `correct` (skor penuh), `partial` (skor sebagian), `wrong` (skor 0), `ungraded` (uraian yang dijawab), dan `null` (belum dijawab), beserta `points` dan `weight`. **Belum mulai:** 200 dengan daftar kosong. Soal yang dihapus dilewati, seperti di paper.
  - (b) Seperti (a), tetapi kunci dikirim ke semua pemegang `exams:monitor`. Paling sederhana dan sesuai bunyi F2-02.4, tetapi pengawas luar memegang kunci selama ujian berlangsung.
  - (c) Seperti v1.6: hanya nomor, jawaban, ragu-ragu, dan status; tanpa isi soal dan tanpa kunci. Paling tertutup, tetapi F2-02.4 (soal bergambar, rumus, dan kunci) harus diubah.
- Catatan: di semua opsi, status *Benar* tetap memberi tahu pengawas bahwa jawaban siswa itu benar. PRC-02 memintanya.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-165 · ANSWERED · 2026-12-29
- Tugas: F2-03.1; memengaruhi F2-03.5 (dialog *Peringatkan*), F2-03.6 (modal siswa), F2-08.1 (linimasa pelanggaran), F3-08 (pengaturan tenant)
- Dokumen: PRD PRC-03 (pesan preset atau bebas; *Saya Mengerti* tercatat), PRC-12, STU-11, SET-06 (preset pesan teguran, P0), 2 (seed otomatis memuat preset), 7.3 (`proctor_warning`), 9 (`GET/PUT /admin/settings` dengan hak Admin); FE §10.4, §11.3 (`warning_ack` di outbox); TASKLIST F2-03.1, F3-08
- Pertanyaan: (1) Di mana preset disimpan, siapa yang mengubahnya, dan bagaimana Pengawas membacanya? Pengawas tidak berhak atas `/admin/settings`, dan rute itu baru dibuat di F3-08. (2) Berapa panjang pesan, dan apa yang terjadi bila kosong? (3) Peserta berstatus apa yang dapat ditegur? (4) Bagaimana teguran sampai ke siswa yang sedang terputus atau memuat ulang halaman? `proctor_warning` hanya dikirim sekali lewat WebSocket.
- Fakta v1.6: lima preset ditulis tetap di layar pengawas (*Tolong jangan keluar dari tab ujian!*; *Fokus pada layar ujian Anda.*; *Dilarang berbicara atau bekerja sama dengan peserta lain.*; *Simpan ponsel Anda dan jangan gunakan selama ujian.*; *Waktu ujian hampir habis, periksa kembali jawaban Anda.*). Pesan maksimal 300 karakter; yang kosong diganti preset pertama. Status peserta tidak diperiksa. Siswa yang sedang terputus tidak pernah melihat teguran itu, walaupun tercatat sebagai terkirim.
- Dampak bila salah: siswa tidak melihat teguran yang menurut laporan sudah dikirim; atau preset dibangun dua kali saat F3-08 dikerjakan.
- Opsi yang terlihat:
  - (a) **Preset di pengaturan tenant, dibaca lewat daftar peserta.** Kolom `tenant_settings.warning_presets` berisi kelima preset v1.6 sebagai bawaan, untuk tenant lama dan baru. `GET /admin/exams/{id}/participants` menyertakannya, seperti `strike_limit`, sehingga tidak ada rute baru. Mengubahnya dikerjakan di F3-08 oleh Admin Sekolah (SET-06). **Pesan:** wajib, 1–300 karakter setelah dipangkas; yang kosong ditolak `validation_failed`, karena dialognya sudah menawarkan preset. **Status:** hanya `berlangsung` dan `diblokir`; selain itu `invalid_transition`. **Pengiriman:** event `proctor_warning` seperti di PRD, dan `GET /student/exams/{id}/state` menyertakan teguran yang belum dikonfirmasi, sehingga tetap muncul setelah koneksi pulih atau halaman dimuat ulang.
  - (b) **Preset tetap di frontend seperti v1.6** sampai F3-08. Tanpa kolom baru sekarang, tetapi sekolah belum punya preset sendiri dan daftarnya dipindah lagi nanti. Pesan, status, dan pengiriman seperti (a).
  - (c) **SET-06 dikerjakan penuh sekarang**, dengan rute membaca dan menyimpan preset sendiri. Sekolah langsung dapat mengubahnya, tetapi menambah rute yang tidak ada di PRD 9 dan mendahului F3-08.
  - (d) Seperti (a), tetapi **tanpa mengirim ulang** teguran lewat `state`, seperti v1.6. Paling kecil, tetapi siswa yang terputus tidak pernah melihat tegurannya.
- Catatan: di semua opsi, izinnya `participants:warn` yang sudah ada di katalog; *Pengawas* dan peran di atasnya memilikinya.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-166 · ANSWERED · 2026-12-29
- Tugas: F2-03.2; memengaruhi F2-03.3 (Buka Kembali dengan waktu), F2-03.5 dan F2-04.2 (dialog), F2-03.6 (timer siswa), F2-06.1 (kumpulkan otomatis), F2-08.1 (linimasa)
- Dokumen: PRD PRC-04 (satu atau semua peserta; preset 5/10/15/30, maks. 120, alasan maks. 200 karakter), PRC-12, STU-10, 7.2, 7.3 (`time_extension` ke `user` atau `students`), 9 (`POST /admin/exams/:id/extend-time`; `{processed, skipped}`; `Idempotency-Key` pada aksi massal); BE §6.2, §13.2; Q-001 (tambahan waktu juga memperpanjang jendela sesi); ADR-0023, ADR-0024, ADR-0025
- Pertanyaan: (1) Pada ujian dengan beberapa sesi, siapa yang dimaksud "semua peserta"? Sesi 1 bisa sedang berjalan sementara Sesi 2 baru mulai nanti. (2) Apakah siswa yang belum menekan *Mulai* ikut mendapat tambahan? (3) Bentuk body untuk satu dan semua peserta? (4) Apakah 120 menit batas per tindakan atau batas total, dan apakah menitnya harus salah satu preset? (5) Siapa yang boleh menambah waktu untuk semua, bila penugasannya hanya satu ruang atau sesi?
- Fakta v1.6: "semua" dicatat sebagai satu baris untuk seluruh ujian, sehingga berlaku bagi semua sesi, termasuk yang belum mulai. Menitnya 1–120 per tindakan tanpa batas total; preset hanya tombol bantu. Peserta yang sudah selesai ditolak. Body tanpa ID peserta berarti semua. Klik ganda menambah dua kali.
- Dampak bila salah: tambahan karena gangguan di Sesi 1 ikut diberikan ke Sesi 2 dan memperpanjang jendelanya, sehingga bisa bertabrakan dengan sesi berikutnya; atau siswa yang terlambat masuk saat gangguan tidak kebagian; atau ID yang lupa dikirim menambah waktu semua orang.
- Opsi yang terlihat:
  - (a) **Semua peserta di sesi yang sedang berjalan.** Satu tindakan mencatat satu baris per sesi yang sudah dibuka dan pengumpulannya belum ditutup. Siswa sesi itu yang belum menekan *Mulai* ikut mendapatnya; sesi yang belum dibuka tidak berubah. Bila tidak ada sesi yang berjalan: `exam_not_open`. **Body:** `{"participant_id": "…"}` untuk satu peserta atau `{"all": true}` untuk semua, ditambah `minutes` dan `reason`; tanpa keduanya, atau dengan keduanya, ditolak `validation_failed`. **Menit:** bilangan bulat 1–120 per tindakan, tanpa batas total, seperti v1.6. **Satu peserta:** semua status kecuali `selesai` (`invalid_transition`). **Izin:** `participants:extend_time` pada peserta itu; untuk semua, pada ujiannya, sehingga penugasan yang hanya satu ruang atau sesi tidak dapat menambah waktu semua orang. **`Idempotency-Key`** wajib untuk keduanya.
  - (b) **Seluruh ujian seperti v1.6**, termasuk sesi yang belum dibuka. Selebihnya seperti (a). Paling sederhana, tetapi sesi berikutnya ikut bertambah tanpa disadari pengawas.
  - (c) **Hanya peserta yang sedang mengerjakan atau diblokir** saat tombol ditekan, dicatat satu baris per peserta. Selebihnya seperti (a). Tidak menyentuh sesi lain, tetapi siswa yang belum menekan *Mulai* karena gangguan yang sama tidak mendapat tambahan, dan jendela masuknya tidak diperpanjang.
- Jawaban: (a) — pemilik produk, 2026-12-29.

## Q-167 · ANSWERED · 2026-12-30
- Tugas: F2-03.3; memengaruhi F2-03.5 (dialog Buka Kembali), F2-03.6 (layar siswa), F2-04.1 (`unblock-all`), F2-08.1 (linimasa)
- Dokumen: PRD AC-02, AC-03 ("diaktifkan kembali menandai `resolved_at/by`, buka blokir menandai `unblocked_at/by`, strike dihitung ulang sejak buka blokir"), PRC-05, PRC-06, PRC-12, 7.2 (`no_time_left`), 7.3 (`unblocked`, `reopened`, `time_extension` untuk Buka Kembali dengan waktu), 9; BE §13.2, §13.5, §13.6; Q-001, Q-130 (`strike_reset_at` diisi `unblock`), ADR-0023, ADR-0029
- Pertanyaan: (1) Apakah strike siswa ikut dihitung ulang setelah *Buka Kembali*, atau hanya setelah *Buka Blokir*? (2) Pelanggaran mana yang ditandai `unblocked_at/by` dan `resolved_at/by`? (3) Kapan waktu dianggap habis (`no_time_left`), padahal di v2.0 jawaban dibatasi tenggat peserta dan jendela sesi? (4) Bentuk body dan isi respons serta event?
- Fakta v1.6: *Buka Kembali* menandai semua pelanggaran `resolved`, dan pelanggaran `resolved` tidak dihitung, sehingga strike mulai lagi dari 0. *Buka Blokir* menandai pelanggaran terakhir saja, yaitu yang menyebabkan blokir. Tambahan waktu Buka Kembali 0–120 menit; ditolak bila sisa waktu setelah ditambah paling banyak 30 detik. Yang diperiksa hanya durasi peserta, bukan jendela sesi.
- Dampak bila salah: siswa yang diblokir lalu dipaksa kumpul dan dibuka kembali langsung terblokir lagi pada pelanggaran pertama; atau strike siswa terhapus padahal sekolah ingin tetap menghitungnya; atau ujian dibuka kembali tetapi jawabannya langsung ditolak karena jendela sesinya sudah tutup.
- Opsi yang terlihat:
  - (a) **Strike dihitung ulang dari 0 setelah Buka Blokir dan setelah Buka Kembali**, seperti v1.6. Riwayat tetap ada: Buka Kembali menandai semua pelanggaran yang belum ditandai dengan `resolved_at/by`, dan Buka Blokir menandai pelanggaran yang menyebabkan blokir dengan `unblocked_at/by`.
  - (b) **Strike hanya dihitung ulang setelah Buka Blokir**, menurut bunyi AC-03. Buka Kembali menandai `resolved_at/by`, tetapi hitungannya berlanjut. Siswa yang dikumpulkan paksa saat diblokir langsung terblokir lagi pada pelanggaran pertama, dan pengawas harus membuka blokirnya.
  - (c) Seperti (b), tetapi strike juga dihitung ulang bila siswa dikumpulkan saat sedang diblokir. Siswa yang mengumpulkan sendiri dengan 3 dari 5 strike melanjutkan dengan 3 strike.
- Catatan: di semua opsi, `reopen` menerima `{minutes?}` 0–120 (pilihan +5/+10/+15/+30 hanya tombol bantu); waktu dianggap cukup bila sisa menurut tenggat peserta **dan** jendela sesi, setelah ditambah, lebih dari 30 detik; `no_time_left` menyertakan `details.needed_minutes`. Tambahan dan perpindahan status dicatat dalam satu transaksi. Buka Blokir tidak memeriksa sisa waktu, seperti v1.6. Izinnya `participants:unblock` dan `participants:reopen` pada peserta, yang dipegang Proktor dan peran di atasnya.
- Jawaban: (a) — pemilik produk, 2026-12-30.

## Q-168 · ANSWERED · 2026-12-30
- Tugas: F2-03.4; memengaruhi F2-03.6 (layar siswa), F2-04.1 (`force-submit-all`), F2-06.1 (kumpul otomatis)
- Dokumen: PRD STU-06 ("perangkat yang dikeluarkan mengirim dulu (maks. 3 detik)"), PRC-07, PRC-08, PRC-12, 7.3; FE §8 (`kick`: "kirim antrean jawaban tertunda (maks. 3 detik)"); ADR-0016; Q-130 (`kick` mengembalikan status ke `terjadwal`), Q-145 (jawaban hanya diterima saat `berlangsung`), Q-146
- Pertanyaan: Apa yang terjadi pada jawaban yang belum terkirim dari perangkat siswa saat pengawas menekan *Keluarkan* atau *Paksa Kumpul*? STU-06 dan FE §8 meminta perangkat yang dikeluarkan mengirimnya dulu, tetapi pada saat itu statusnya sudah `terjadwal`, sehingga Q-145 menolak kirimannya. Untuk *Paksa Kumpul* tidak ada dokumen yang mengaturnya.
- Fakta v1.6: *Keluarkan* langsung menutup halaman ujian; jawaban yang belum terkirim hilang. *Paksa Kumpul* menilai jawaban yang sudah tersimpan di server.
- Dampak bila salah: jawaban terakhir siswa hilang tanpa pemberitahuan; atau jawaban masih berubah sesudah nilainya dihitung.
- Opsi yang terlihat:
  - (a) **Keluarkan** memberi kelonggaran 5 detik, sama dengan ADR-0016: kiriman terakhir dari perangkat yang baru dikeluarkan tetap disimpan walaupun statusnya sudah `terjadwal`. **Paksa Kumpul** langsung menutup ujian dan menilai jawaban yang sudah tersimpan di server, seperti v1.6.
  - (b) Seperti (a), dan *Paksa Kumpul* juga menerima kiriman terakhir selama 5 detik, lalu nilainya dihitung ulang.
  - (c) Tanpa kelonggaran untuk keduanya, seperti v1.6. STU-06 dan FE §8 diubah lewat ADR.
- Catatan: di semua opsi, keduanya hanya untuk peserta `berlangsung` atau `diblokir` (Q-130); selain itu `invalid_transition`. Siswa yang dikeluarkan sebelum mulai memakai *Keluarkan sesi lama* (AUTH-07). *Keluarkan* tidak menghentikan waktu dan tidak mengembalikan strike ke 0, seperti v1.6; siswa masuk lagi lewat *Mulai* dan melanjutkan jawabannya. *Paksa Kumpul* staf dicatat di `exam_force_submits` tanpa alasan, dan setiap pemakaiannya masuk log keputusan izin sensitif (PRD 3.3).
- Jawaban: (a) — pemilik produk, 2026-12-30.

## Q-169 · ANSWERED · 2026-12-30
- Tugas: F2-03.6; memengaruhi F2-04.1 (`force-submit-all`), F2-06.1 (kumpul otomatis), yang mengirim `force_submitted` yang sama
- Dokumen: FE §10.4 ("`force_submitted`, `kick`, `force_logout` | Siswa: alur §8") berbeda dengan FE §8, yang hanya menyebut `force_logout`/`kick` dan berakhir di `/login`; PRD STU-13 (ke halaman login hanya untuk siswa yang dikeluarkan); FE §11.1 (selesai → halaman hasil); ADR-0031 (*Paksa Kumpul* tidak mencabut sesi). FE §10.4 ("`unblocked`, `reopened` | Siswa: lanjutkan ujian") berbeda dengan FE §11.5 (siswa yang diblokir sudah keluar ke daftar ujian) dan STU-02 (token diisi sebelum mulai)
- Pertanyaan: (1) Ke mana siswa dibawa sesudah *Paksa Kumpul*: halaman login, atau halaman hasil? (2) Sesudah *Buka Blokir* dan *Buka Kembali*, apakah siswa langsung melanjutkan, atau mengisi token lagi dari daftar ujian?
- Fakta v1.6: *Paksa Kumpul* menutup ujian, lalu menampilkan dialog "Ujian Dikumpulkan oleh Pengawas"; siswa tetap masuk. *Buka Blokir* membuka lagi halaman ujian dengan tombol *Lanjutkan Ujian*, tanpa token.
- Dampak bila salah: siswa yang dipaksa kumpul harus login ulang tanpa alasan dan tidak melihat hasilnya; atau siswa yang blokirnya dibuka kehilangan waktu ujian karena menunggu token dari pengawas.
- Opsi yang terlihat:
  - (a) Seperti v1.6. **Paksa Kumpul**: keluar layar penuh, ke halaman hasil, dengan dialog penjelasan; siswa tetap masuk. **Buka Blokir dan Buka Kembali**: dialog dengan tombol *Lanjutkan Ujian* yang langsung membuka halaman pengerjaan tanpa token, karena pengawas baru saja mengizinkannya. Bila dialog ditutup, tombol *Lanjutkan* di daftar ujian tetap meminta token.
  - (b) **Paksa Kumpul** seperti (a). **Buka Blokir dan Buka Kembali** hanya memperbarui daftar ujian dengan pemberitahuan; siswa menekan *Lanjutkan* dan mengisi token.
  - (c) Menurut bunyi FE §10.4: **Paksa Kumpul** berakhir di halaman login, sehingga sesi siswa juga diakhiri dan ADR-0031 perlu diubah. **Buka Blokir dan Buka Kembali** seperti (a).
- Jawaban: (a) — pemilik produk, 2026-12-30.

## Q-170 · ANSWERED · 2026-12-30
- Tugas: F2-04.1; memengaruhi F2-04.2 (dialog massal)
- Dokumen: PRD PRC-05 ("*Buka Semua Blokir* (daftar nama, Pilih Semua, laporan yang gagal)"), PRC-07 (massal dari kartu *Sedang Ujian*), 9 (`unblock-all`, `force-submit-all`; `{processed, skipped: [{id, reason}]}`; `Idempotency-Key` wajib); FE §17; ADR-0022, ADR-0030, ADR-0031
- Pertanyaan: Dokumen menetapkan rute dan bentuk respons, tetapi tidak isi permintaannya. (1) Apakah permintaan menyebut peserta yang dipilih, atau berlaku untuk semua peserta ujian saat itu? (2) Kode alasan apa di `skipped`? (3) Apa yang terjadi pada peserta di luar cakupan penugasan pengawas?
- Fakta v1.6: dialog selalu mengirim daftar peserta yang dipilih. Tanpa daftar, server memproses semua peserta yang memenuhi syarat, termasuk yang diblokir pada paksa kumpul. Peserta yang statusnya sudah berubah dilewati tanpa laporan.
- Dampak bila salah: siswa yang tidak pernah dilihat pengawas di dialog ikut dikumpulkan paksa; atau peserta yang gagal tidak dapat disebutkan alasannya di F2-04.2.
- Opsi yang terlihat:
  - (a) **Hanya peserta yang dipilih.** Body `{participant_ids}` wajib, 1–200 ID per permintaan (batas yang sama dengan keputusan perangkat, F2-11.2); *Pilih Semua* mengirim semua ID yang tampil, dan lebih dari itu dibagi beberapa permintaan. Alasan `skipped`: `not_found`, `forbidden` (di luar cakupan penugasan), `not_blocked` (Buka Blokir, status bukan `diblokir`), `not_running` (Paksa Kumpul, belum mulai atau sudah dikeluarkan), `finished` (sudah `selesai`), dan `failed` (gangguan server pada peserta itu). Paksa Kumpul berlaku untuk `berlangsung` dan `diblokir`, sama dengan aksi satuannya.
  - (b) Seperti (a), tetapi tanpa `participant_ids` server memproses semua peserta yang memenuhi syarat, seperti v1.6. Siswa yang baru mulai setelah dialog dibuka ikut terkena.
  - (c) Seperti (a), tetapi satu peserta di luar cakupan membuat seluruh permintaan ditolak 403.
- Jawaban: (a) — pemilik produk, 2026-12-30.

## Q-171 · ANSWERED · 2026-12-30
- Tugas: F2-06.1; memengaruhi F2-06.2 (pratinjau), F2-07.1 dan F2-07.2 (lonceng dan kartu *Tindakan Sistem*), F2-08.1 (linimasa)
- Dokumen: PRD PRC-10, NTF-04, 7.3 (`system_notice` ke staff dan exam staff, tanpa isi; `force_submitted` "Paksa kumpul staf atau sistem"), EXM-10, 4.6 (toleransi simpan jawaban bawaan 5 menit), 10.5; BE §12, §13.2 (`auto_submit = now > tenggat_peserta + 2 menit`); Q-145 (jawaban hanya diterima saat `berlangsung`), Q-169; ADR-0031 (data `force_submitted` = `{exam_id}`)
- Pertanyaan: (1) Apa isi `system_notice`? (2) Dialog siswa sekarang selalu berjudul "Ujian dikumpulkan oleh pengawas", karena `force_submitted` tidak menyebut pelakunya. Bagaimana siswa diberi tahu bahwa sistem yang mengumpulkan karena waktunya habis? (3) Kumpul otomatis berjalan 2 menit sesudah tenggat, sedangkan jawaban susulan dari perangkat yang offline diterima sampai toleransi tenant (bawaan 5 menit). Sesudah dikumpulkan, jawaban itu ditolak. Mana yang didahulukan?
- Fakta v1.6: pemberitahuan staf berisi ID ujian, judul ujian, dan jumlah peserta putaran itu; putaran baru menggantikan kartu ujian yang sama. Siswa membaca "Waktu ujian Anda telah habis. Jawaban yang sudah tersimpan dikumpulkan otomatis oleh sistem." Batasnya tetap 2 menit, dengan toleransi simpan 5 menit yang sama.
- Dampak bila salah: siswa mengira pengawas yang menghentikan ujiannya; kartu dan lonceng dibangun di atas isi event yang berubah; atau jawaban siswa yang baru tersambung lagi sesudah 2 menit tidak ikut dinilai.
- Opsi yang terlihat:
  - (a) Seperti v1.6.
    - **`system_notice`** ke `staff` dan `exam:{id}:staff`: `{kind, exam_id, exam_title, count}`; `kind` = `auto_submit`, `count` = peserta yang dikumpulkan pada putaran itu. Satu per ujian per putaran, dan tidak dikirim bila tidak ada yang dikumpulkan.
    - **`force_submitted`** menjadi `{exam_id, reason}`: `reason` = `time_over` bila oleh sistem, `null` bila oleh pengawas (nilai yang sama dengan `exam_force_submits.reason`). Untuk `time_over`, dialog siswa berjudul "Waktu ujian habis" dan menjelaskan bahwa jawaban yang sudah tersimpan dikumpulkan otomatis.
    - **Batas 2 menit** dipakai apa adanya (PRC-10). Jawaban susulan sesudah peserta dikumpulkan tidak ikut dinilai.
  - (b) Seperti (a), tetapi sistem menunggu sampai toleransi simpan jawaban tenant habis bila toleransinya lebih dari 2 menit (bawaan: 5 menit sesudah tenggat), sehingga jawaban susulan yang masih sah tetap dinilai. PRC-10 dan BE §13.2 diubah lewat ADR.
  - (c) Seperti (a), tetapi `force_submitted` tidak berubah dan judul dialog siswa dibuat netral untuk keduanya: "Ujian Anda sudah dikumpulkan".
- Jawaban: (a) — pemilik produk, 2026-12-30.

## Q-172 · ANSWERED · 2026-12-30
- Tugas: F2-06.2; memengaruhi F2-09.4 (`proctor_scope`) dan F3-08 (pengaturan tenant), yang memakai rute dan halaman yang sama
- Dokumen: PRD PRC-11 ("tampilkan jumlah peserta dari ujian lama yang akan langsung dikumpulkan dan minta konfirmasi"), SET-02, AUD-02 (perubahan pengaturan masuk audit), 3.3 (`settings:security` terkunci), 9 (`GET/PUT /admin/settings`, hak Admin, tanpa bentuk isi), 11.1 (fitur `settings`); FE §4 dan §16 (`SettingCard`); Q-032 (cache `host:{host}` dihapus saat pengaturan berubah); Q-171; TASKLIST F3-08 (SET-01..06)
- Pertanyaan: (1) `GET/PUT /admin/settings` dijadwalkan di F3-08, dan isinya tidak tertulis. Apakah rute itu dibuat sekarang hanya untuk sakelar ini, atau sakelarnya menunggu? (2) Dari mana jumlah peserta untuk pratinjau dibaca? PRD 9 tidak punya rutenya. (3) Di halaman mana sakelarnya? Belum ada halaman Pengaturan.
- Fakta v1.6: sakelar ada di Pengaturan → Keamanan dan disimpan lewat `PUT /admin/settings`. Tidak ada jumlah peserta; hanya peringatan "Periksa Live Monitoring dulu".
- Dampak bila salah: rute atau halaman dibangun dua kali saat F3-08; atau ratusan ujian lama terkumpul sekaligus tanpa disadari admin.
- Opsi yang terlihat:
  - (a) **Rute dan halaman dibuat sekarang, isinya hanya sakelar ini.**
    - **`GET /admin/settings`** (izin `settings:view`) → `{auto_submit_expired}`. **`PUT /admin/settings`** (izin `settings:security` untuk field ini) menerima field yang ingin diubah saja dan mengembalikan pengaturan terbaru. F3-08 menambah field dan bagian lain di rute yang sama.
    - **Pratinjau** lewat rute baru `GET /admin/settings/auto-submit-preview` (izin `settings:security`) → `{total, exams: [{exam_id, title, count}]}`, dihitung dengan kueri yang sama dengan job, sehingga jumlahnya sama dengan putaran pertama.
    - **Halaman `/admin/settings`**, menu *Pengaturan* untuk pemegang `settings:view`, bagian *Keamanan* berisi satu `SettingCard`. Menyalakan selalu meminta konfirmasi yang menyebut jumlah peserta per ujian; mematikan langsung berlaku.
    - **Audit** mencatat nilai lama dan baru dengan aksi `settings:security`.
  - (b) Seperti (a), dan seluruh SET-02 dikerjakan sekaligus: batas strike, toleransi waktu, dan kebijakan password. Kebijakan password belum punya kolom dan aturannya, sehingga perlu pertanyaan tersendiri.
  - (c) Tugas ini menunggu F3-08. Kumpul otomatis tidak dapat dinyalakan sekolah sampai Fase 3.
- Jawaban: (a) — pemilik produk, 2026-12-30.

## Q-173 · ANSWERED · 2026-12-31
- Tugas: F2-07.1; memengaruhi F2-07.2 dan F2-07.3 (kartu dan lonceng), F2-09.3 (cakupan penugasan)
- Dokumen: PRD NTF-02 ("semua tetap tercatat di lonceng"), NTF-04, NTF-05 ("lonceng notifikasi persisten per pengguna, dengan tautan langsung ke Live Monitoring ujian terkait"), NTF-06 (hanya staf tenant yang sama), PRC-13, 7.3, 8 (`notifications` di kelompok operasional, tanpa kolom), 9 (tidak ada rutenya), 10.3 (retensi, tidak menyebut notifikasi); BE §11.3 (kanal `staff` untuk peran staf aktif), §12 (`retention_purge` harian); Q-046 (`retention_purge` belum punya tugas), Q-157, Q-171, ADR-0022 (`decided` tidak membunyikan lonceng); TASKLIST F2-07.1 (catatan "rute membaca dan menandai notifikasi, dan masa simpannya")
- Pertanyaan: (1) Apakah tiap kejadian disimpan sebagai satu baris per staf, atau satu baris per kejadian dengan penanda baca per staf? (2) Rute apa yang membaca dan menandai notifikasi, dan siapa yang boleh? (3) Berapa lama notifikasi disimpan, dan apa yang menghapusnya? (4) Kejadian apa saja yang masuk lonceng?
- Fakta v1.6: lonceng hanya ada di memori browser, sehingga hilang saat halaman dimuat ulang dan kosong bagi staf yang sedang offline. Isinya pelanggaran, kejadian perangkat, dan Tindakan Sistem, dengan tautan ke `/admin/exams/{id}/monitoring`. Membuka lonceng menandai semuanya sudah dibaca. Tidak ada tombol hapus per entri.
- Dampak bila salah: 200 pelanggaran di sekolah dengan 100 staf menjadi 20.000 baris dalam 10 detik; staf yang ditugaskan belakangan atau dibatasi per ruang (F2-09.3) melihat daftar yang salah; atau nama siswa tersimpan tanpa batas waktu.
- Opsi yang terlihat:
  - (a) **Satu baris per kejadian, penanda baca per staf.**
    - **Tabel** `notifications` (satu baris per kejadian) dan `notification_reads` (satu baris per staf: sudah dibaca sampai notifikasi mana). Yang boleh dilihat diputuskan saat dibaca, sehingga F2-09.3 cukup menambah syarat di satu tempat. Staf tidak melihat kejadian dari sebelum akunnya dibuat.
    - **Isi:** `violation`; `device_event` jenis `account_in_use`, `approval_requested`, `reset_requested`, dan `switched`; `system_notice`. `decided`, Indikasi Fokus, dan perubahan status tidak masuk. Baris pelanggaran disimpan dalam transaksi yang sama dengan pelanggarannya. Kejadian perangkat dan Tindakan Sistem disimpan sesudah kejadiannya selesai dan sebelum event-nya dikirim; bila penyimpanannya gagal, login atau pengumpulan tetap berhasil dan galatnya dicatat di log.
    - **`GET /admin/notifications?cursor&limit`** mengembalikan `{items, unread, next_cursor}`, terbaru di atas. Tiap entri: `id`, `kind`, `created_at`, `read`, `exam_id`, judul ujian, siswa dan kelasnya bila ada, dan rincian menurut jenisnya. `unread` berhenti di 100 agar cepat dihitung ("99+").
    - **`POST /admin/notifications/read`** dengan `{up_to}` menandai semua sampai entri itu sudah dibaca, seperti membuka lonceng di v1.6. Kejadian yang masuk sesudahnya tetap belum dibaca.
    - **Hak:** semua pemegang peran staf aktif, sama dengan kanal `staff` (BE §11.3). Tidak ada izin baru.
    - **Masa simpan 30 hari**, dihapus job harian `retention_purge` yang untuk sekarang hanya mengurus notifikasi. Catatan pelanggaran dan perangkat yang asli tidak ikut terhapus.
  - (b) Satu baris per staf per kejadian. Penanda baca bisa per entri, tetapi jumlah barisnya berlipat sebanyak staf, penerimanya ditetapkan saat kejadian, dan cakupan penugasan yang berubah tidak berlaku surut.
  - (c) Tanpa tabel kejadian: lonceng menggabungkan `exam_violations`, `device_change_requests`, `login_logs`, dan `exam_force_submits` saat dibaca. Tidak ada data ganda, tetapi kuerinya berat, `login_logs` memuat setiap penolakan (bukan paling banyak sekali per menit seperti Q-157) tanpa ujiannya, dan PRD 8 menyebut tabel `notifications`.
- Jawaban: (a), dengan masa simpan 30 hari dan ADR karena menambah tabel, dua rute, dan job — pemilik produk, 2026-12-31.

## Q-174 · ANSWERED · 2026-12-31
- Tugas: F2-07.2; memengaruhi F2-07.3 (lonceng) dan F2-09.3 (cakupan penugasan)
- Dokumen: PRD NTF-01 (satu kartu per siswa per ujian, hitungan *ke-n dari maks*, tautan buka blokir), NTF-02, NTF-03 ("bunyi sekali per gelombang (paling sering tiap 10 detik)"; "permintaan izin bertahan sampai ditangani"), NTF-04, kriteria 6.9 ("200 pelanggaran … bunyi terdengar sekali"), AUTH-07 ("*Keluarkan sesi lama* dari notifikasi"), 7.3; FE §10.4, §16; Q-134 (isi `violation`), Q-157 (isi `device_event`), Q-158 dan ADR-0022 (`decided` hanya ke staf ujian)
- Pertanyaan: (1) Kartu pelanggaran tampil di semua halaman staf dan menyebut siswanya, tetapi `violation` hanya memuat ID siswa dan ID ujian. Dari mana namanya? (2) Permintaan izin bertahan "sampai ditangani", tetapi `decided` hanya dikirim ke staf ujian itu dan tidak menyebut siswanya. Bagaimana kartu di halaman lain tahu permintaannya sudah diputuskan pengawas lain? (3) NTF-03 mengatur bunyi untuk perangkat saja, sedangkan kriteria penerimaannya menuntut bunyi untuk pelanggaran. Kejadian mana yang berbunyi? (4) Tombol *Keluarkan sesi lama* di notifikasi (AUTH-07) sudah punya rute, tetapi tidak ada tugas untuk tampilannya. Apakah masuk F2-07.2?
- Fakta v1.6: pesan pelanggaran memuat nama siswa dan tanda diblokir. Kartu permintaan izin bertahan sampai ditutup sendiri, walaupun sudah diputuskan pengawas lain. Hanya kejadian perangkat yang berbunyi, paling sering tiap 10 detik; pindah perangkat yang berhasil, pelanggaran, dan Tindakan Sistem tidak berbunyi. Kartu "login ditolak" punya tombol *Keluarkan sesi lama* dengan konfirmasi.
- Dampak bila salah: kartu tanpa nama tidak berguna; pengawas mengejar permintaan yang sudah selesai; atau 200 staf memuat ulang data bersamaan saat pelanggaran beruntun.
- Opsi yang terlihat:
  - (a) **Event dilengkapi, kartu hilang begitu diputuskan.**
    - **`violation`** ditambah `student_name`, `class_name`, `exam_title`, dan `blocked` (pelanggaran ini memblokir siswa). Field lama tidak berubah.
    - **`decided`** dikirim juga ke kanal `staff`, dengan `student_ids` yang diputuskan. Baris permintaan siswa itu hilang dari kartu. Event ini tidak masuk lonceng dan tidak berbunyi.
    - **Bunyi:** pelanggaran, login ditolak, dan permintaan izin, satu gelombang bersama paling sering tiap 10 detik. Pindah perangkat yang berhasil, `decided`, dan Tindakan Sistem tidak berbunyi.
    - ***Keluarkan sesi lama*** masuk F2-07.2: di baris "login ditolak" dengan konfirmasi, hanya bagi pemegang `students:end_session`.
    - Kartu siswa yang diblokir bertahan sampai ditutup atau tautannya dibuka. Butuh ADR karena mengubah isi event.
  - (b) **Event tetap; kartu mengambil isinya dari `GET /admin/notifications`** (F2-07.1), paling sering sekali per detik. Tidak ada event yang berubah, tetapi setiap staf yang terhubung mengirim permintaan REST selama pelanggaran beruntun, kartu tertunda, dan pertanyaan (2) tetap tidak terjawab.
  - (c) **Seperti v1.6:** `violation` dilengkapi seperti (a), tetapi kartu permintaan izin bertahan sampai ditutup sendiri dan pelanggaran tidak berbunyi. Perubahannya paling kecil, tetapi tidak memenuhi "sampai ditangani" dan "bunyi terdengar sekali".
- Jawaban: (a), dengan ADR karena mengubah isi `violation` dan penerima `decided` — pemilik produk, 2026-12-31.

## Q-175 · ANSWERED · 2026-12-31
- Tugas: F2-08.1; memengaruhi F2-08.2 (halaman Laporan Pelanggaran dan ekspor Excel) dan F2-09.3 (cakupan penugasan)
- Dokumen: PRD AUD-01 (satu linimasa untuk enam jenis kejadian; filter jenis, kelas, peserta), AC-03 (penanda `resolved_at/by` dan `unblocked_at/by`), PRC-12, 9 (dua rute: `/violations` dan `/focus-indicators`, izin `violations:view`; paginasi cursor); TASKLIST F2-08.1 (paginasi cursor tetap urut lintas jenis); Q-157 (permintaan perangkat menjadi catatan di Laporan Pelanggaran), Q-166 (tambahan waktu dicatat satu baris per sesi)
- Pertanyaan: (1) Linimasanya satu, tetapi rutenya dua. Apa isi masing-masing? (2) Tambahan waktu untuk semua peserta dicatat satu baris per sesi, tanpa siswa dan kelas. Bagaimana baris itu tampil, dan apakah ikut muncul saat disaring menurut kelas atau peserta? (3) Buka Blokir, Buka Kembali, dan Keluarkan tidak termasuk enam jenis di AUD-01. Apakah tampil sebagai baris sendiri? (4) Urutannya dari yang terlama atau yang terbaru?
- Fakta v1.6: `/violations` mengembalikan lima daftar terpisah tanpa indikasi fokus, `/focus-indicators` satu daftar, semuanya tanpa paginasi; browser yang menggabungkannya, terlama lebih dulu. Tambahan untuk semua peserta tampil satu baris "Semua peserta" berkelas "-", dan tetap ikut diekspor walaupun daftarnya disaring menurut kelas atau nama. Buka Blokir dan Buka Kembali hanya tampil sebagai status dan nama staf di baris pelanggarannya; Keluarkan tidak tampil.
- Dampak bila salah: halaman tidak dapat mengurutkan lintas jenis bila daftarnya terpisah dan berhalaman; pengawas mengira siswa tidak pernah mendapat tambahan waktu; atau F2-08.2 dibangun di atas bentuk yang berubah.
- Opsi yang terlihat:
  - (a) **Server yang menggabungkan.**
    - **`/violations`** berisi keenam jenis dalam satu daftar bercursor, dengan saringan `kind` (boleh lebih dari satu), `class_id`, dan `student_id`. **`/focus-indicators`** berbentuk sama, tetapi hanya berisi indikasi fokus.
    - **Tambahan untuk semua peserta** satu baris per sesi, menyebut nama sesinya, tanpa siswa dan kelas. Saat disaring menurut kelas atau peserta, baris itu ikut tampil hanya bila kelas atau peserta itu ada di sesi tersebut.
    - **Buka Blokir dan Buka Kembali** tampil di baris pelanggarannya (waktu dan nama staf), seperti v1.6. Keluarkan tidak tampil, sesuai AUD-01.
    - **Urutan** terlama lebih dulu, seperti v1.6; kejadian baru selalu masuk di halaman terakhir.
  - (b) Seperti (a), tetapi Buka Blokir, Buka Kembali, dan Keluarkan juga tampil sebagai baris sendiri dengan pelakunya. Laporannya lebih lengkap, tetapi melampaui AUD-01 sehingga butuh ADR.
  - (c) **Seperti v1.6:** `/violations` tanpa indikasi fokus, `/focus-indicators` terpisah, dan browser yang menggabungkan. Halaman harus memuat kedua daftar sampai habis sebelum dapat mengurutkannya, sehingga kriteria "cursor tetap urut lintas jenis" hanya terpenuhi di masing-masing rute.
- Catatan: di semua opsi, izinnya `violations:view` pada ujiannya, dan pelaku ditulis `staff` beserta namanya atau `system`. Alamat IP perangkat tidak disertakan, karena laporan ini juga dapat dibuka Guru; panel perangkat (`devices:decide`) tetap menampilkannya.
- Jawaban: (a) — pemilik produk, 2026-12-31.

## Q-176 · ANSWERED · 2026-12-31
- Tugas: F2-08.2; memengaruhi F3-01 (ekspor Excel daftar nilai)
- Dokumen: PRD AUD-01 (ekspor Excel, tanpa menyebut izinnya), AUD-02 (ekspor data dicatat di audit), 3.2 (`exports:create` izin sensitif: "setiap pemakaian tercatat di audit"), ABAC-04 (ekspor ditolak saat impersonasi), 4 (Excel ditulis dengan `rust_xlsxwriter`), 9 (rute ekspor laporan tidak ada; operasi panjang menjawab `202` + `job_id`); katalog izin; TASKLIST F2-08.2 (isi Excel sama dengan daftar setelah difilter); Q-156 (ekspor Word paket soal disusun browser tanpa `exports:create` dan tanpa audit)
- Pertanyaan: (1) Excel disusun di server atau di browser, dan dengan izin apa? (2) Apakah berkasnya hanya berisi daftar kejadian, atau juga lembar rekap per siswa seperti v1.6?
- Fakta: `violations:view` dipegang Pengawas, Proktor, Guru, dan peran di atasnya, sedangkan `exports:create` tidak dipegang Pengawas dan Proktor. Ekspor yang disusun browser tidak dapat dicatat atau ditolak server. Frontend belum punya pustaka Excel; server sudah memakai `rust_xlsxwriter`.
- Fakta v1.6: browser yang menyusun, siapa pun yang dapat membuka laporan dapat mengekspor, dan tidak dicatat. Berkasnya berisi dua lembar: *Rekap Siswa* (jumlah pelanggaran, teguran, tambahan waktu, dan seterusnya per siswa) dan *Detail Kejadian*.
- Dampak bila salah: data pelanggaran siswa keluar tanpa jejak, atau dapat diekspor staf platform yang sedang impersonasi; atau pengawas yang biasa mencetak laporan di v1.6 tidak lagi bisa melakukannya.
- Opsi yang terlihat:
  - (a) **Server, dengan `exports:create`.** Rute baru `POST /admin/exams/{id}/violations/export` menerima saringan yang sama dengan daftarnya dan langsung menjawab berkas `.xlsx`, tanpa job. Setiap ekspor dicatat di audit beserta pelaku, ujian, dan saringannya, dan ditolak saat impersonasi. Pengawas dan Proktor tetap dapat membuka laporannya, tetapi tidak melihat tombol ekspor. Isinya satu lembar: baris dan urutan yang sama dengan daftar.
  - (b) **Server, dengan `violations:view`.** Seperti (a), termasuk audit dan penolakan saat impersonasi, tetapi semua yang dapat membuka laporan dapat mengekspornya, seperti v1.6.
  - (c) **Browser, dengan `violations:view`**, seperti v1.6 dan Q-156. Tanpa rute baru, tetapi ekspornya tidak tercatat dan tetap bisa dilakukan saat impersonasi, sehingga menyimpang dari AUD-02 dan ABAC-04.
  - Lembar *Rekap Siswa* dapat ditambahkan pada (a) dan (b), dihitung dari kejadian yang lolos saringan.
- Jawaban: (a), satu lembar tanpa rekap — pemilik produk, 2026-12-31.

## Q-177 · ANSWERED · 2026-12-31
- Tugas: F2-09.1; memengaruhi F2-09.2, F2-09.3 (cakupan daftar, langganan, notifikasi), dan F2-09.4 (`enforce`)
- Dokumen: PRD 3.2 (Koordinator: "semua Laporan Pelanggaran"; Support: melihat data tenant lewat impersonasi), 3.3 (`proctor_scope`; "Pengawas Ruang 3" adalah satu penugasan), ABAC-05, AUTH-07, PRC-13; BE §9.3 (cakupan ruang mencocokkan ujian dan ruang), §9.6 (teks ABAC-05; hanya cabang Operator dan Admin Sekolah yang dikecualikan), §11.3; ADR-0022 (keputusan perangkat bagi penugasan ruang "perlu ditinjau di tugas itu"); katalog izin (`violations:view` termasuk `proctoring_actions`, `students:end_session` bersumber daya `User`)
- Pertanyaan: saat sekolah memilih `assigned_only`, (1) apakah Koordinator Kurikulum, Guru, dan Support tetap dapat membuka Laporan Pelanggaran tanpa penugasan? (2) Siapa yang boleh memakai *Keluarkan sesi lama*, yang rutenya tidak menyebut ujian? (3) Apa yang dapat dibuka staf yang penugasannya hanya satu ruang atau satu sesi, padahal halaman pengawasan berlaku untuk seluruh ujian?
- Fakta:
  - Dengan teks ABAC-05 di BE, Koordinator, Guru, dan Support yang bercakupan tenant ditolak membuka Laporan Pelanggaran; Support juga ditolak di Live Monitoring.
  - Penugasan bercakupan ujian, sesi, atau ruang tidak pernah cocok dengan akun siswa, sehingga *Keluarkan sesi lama* hanya tersisa bagi Operator dan Admin Sekolah.
  - Penugasan ruang atau sesi sudah berlaku untuk aksi per peserta (peringatkan, tambah waktu, buka blokir, buka kembali, keluarkan, paksa kumpul, termasuk yang massal). Daftar peserta, detail jawaban, langganan, permintaan perangkat, dan Laporan Pelanggaran memeriksa seluruh ujian, sehingga dijawab 403. Kebijakan ABAC hanya mempersempit izin, jadi ABAC-05 tidak dapat membukanya.
- Dampak bila salah: setelah `enforce`, Koordinator kehilangan laporan yang dijanjikan PRD, Proktor tidak dapat menolong siswa yang akunnya masih terpakai di perangkat lain, atau Pengawas Ruang 3 tidak dapat membuka Live Monitoring sama sekali. Sebaliknya, bila dibuka tanpa saringan, ia melihat siswa ruang lain.
- Opsi yang terlihat:
  - (a) **Cakupan mengikuti tugas tiap peran.**
    - **Laporan Pelanggaran.** Koordinator tetap melihat semuanya. Guru hanya melihat laporan ujian yang ia buat. Support tetap dapat melihat, tanpa mengubah apa pun.
    - ***Keluarkan sesi lama*** boleh dipakai bila ujian siswa saat itu termasuk penugasannya. Ujiannya dicari seperti pada pengajuan reset login: yang sedang dikerjakan, atau ujian hari itu.
    - **Penugasan ruang atau sesi.** Halaman pengawasan terbuka, tetapi isinya hanya siswa ruang atau sesi itu: daftar peserta, detail jawaban, langganan, permintaan perangkat, dan Laporan Pelanggaran. *Tambah Waktu* untuk semua peserta tetap membutuhkan penugasan satu ujian penuh.
    - **Pembagian kerja.** F2-09.1 mengerjakan kebijakan, laporan, dan *Keluarkan sesi lama*. Halaman bagi penugasan ruang atau sesi tetap 403 sampai saringannya selesai di F2-09.3, yang diperluas dengan detail jawaban, permintaan perangkat, dan Laporan Pelanggaran.
  - (b) Seperti (a), tetapi Guru tetap melihat laporan semua ujian, seperti sekarang.
  - (c) **Teks BE apa adanya.** Tanpa penugasan, hanya Operator dan Admin Sekolah yang dapat membuka Laporan Pelanggaran dan memakai *Keluarkan sesi lama*. Penugasan ruang atau sesi hanya berguna untuk aksi per peserta, sehingga PRC-13 dan kriteria F2-09.3 tidak terpenuhi.
- Catatan: di semua opsi, perilaku bawaan (semua ujian) tidak berubah, dan ABAC-05 berjalan `shadow` sampai F2-09.4. Nilai `all` di database diganti `all_exams` lewat migrasi, mengikuti PRD. Opsi (a) dan (b) mengubah teks ABAC-05 di BE §9.6, sehingga membutuhkan ADR-0034.
- Jawaban: (a) — pemilik produk, 2026-12-31.

## Q-178 · ANSWERED · 2026-12-31
- Tugas: F2-09.2; memengaruhi F2-09.3 (langganan yang berakhir) dan F2-09.4 (`enforce`)
- Dokumen: PRD 3.2 (Pengawas: Daftar Hadir, isi Berita Acara, Laporan Pelanggaran ujiannya), 3.4 (SSD pembuat paket ↔ Pengawas), ABAC-06, ABAC-07, ADM-04; BE §9.6 (`assignment_window_ok`, `conflict_of_interest`; ABAC-06/07 "ditulis dengan pola yang sama"); `tenant_settings.proctor_assignment_before_minutes` / `_after_minutes` (30 / 60); Q-059, Q-129, ADR-0029 (tambah waktu menggeser akhir jendela), ADR-0034
- Pertanyaan: (1) Untuk penugasan satu ujian penuh yang bersesi banyak, jendela mana yang dipakai ABAC-06? (2) Apakah batas waktunya juga menutup Laporan Pelanggaran, Daftar Hadir, dan Berita Acara, yang biasanya diselesaikan sesudah ujian? (3) Siapa yang dibatasi ABAC-07?
- Fakta:
  - ABAC-06 di PRD berlaku untuk penugasan, tanpa membedakan aksi langsung (paksa kumpul, tambah waktu) dari dokumen.
  - `administration:*` dan `violations:view` termasuk grup pengawasan. Rute Daftar Hadir dan Berita Acara baru dibuat di F3.
  - Larangan menugaskan pemilik paket sebagai Pengawas ujiannya sudah ada (Q-129, bawaan mati), tetapi hanya memeriksa peran Pengawas saat penugasan dibuat. ABAC-07 memeriksa saat aksi dilakukan.
- Dampak bila salah: setelah `enforce`, pengawas kehilangan akses di tengah ujian yang waktunya ditambah atau di jeda antarsesi, atau tidak dapat menyelesaikan Berita Acara keesokan harinya.
- Opsi yang terlihat:
  - (a) **Batas waktu hanya untuk pengawasan langsung.**
    - **Aksi atas satu siswa** mengikuti jendela sesi siswa itu. **Halaman seluruh ujian** terbuka dari 30 menit sebelum sesi pertama sampai 60 menit setelah sesi terakhir, tanpa jeda di antaranya; bagi penugasan sesi, jendela sesinya sendiri. Akhir jendela mengikuti Tambah Waktu.
    - **Laporan Pelanggaran, Daftar Hadir, dan Berita Acara** terbuka pada awal yang sama, tetapi tidak ditutup sesudah ujian.
    - **ABAC-07** (bawaan mati) melarang pemilik paket mengawasi ujian yang memakai paketnya, termasuk dengan penugasan sekolah. Operator dan Admin Sekolah tidak dibatasi. Laporan Pelanggaran ujian buatannya tetap terbuka (ADR-0034).
  - (b) Seperti (a), tetapi ketiga dokumen itu juga ditutup 60 menit setelah sesi terakhir, sesuai bunyi PRD. Sesudahnya hanya Operator dan Admin Sekolah yang dapat membukanya.
  - (c) Seperti (a), tetapi halaman seluruh ujian hanya terbuka di sekitar tiap sesi, sehingga tertutup di jeda panjang antarsesi.
- Catatan: di semua opsi, ABAC-06 hanya membatasi penugasan bercakupan ujian, sesi, atau ruang; Operator, Admin Sekolah, dan penugasan sekolah tidak dibatasi waktu. Angkanya dibaca dari `tenant_settings`. ABAC-06 bawaan `shadow`, ABAC-07 bawaan `off`. Opsi (a) menyempitkan bunyi ABAC-06 di PRD, sehingga membutuhkan ADR-0035.
- Jawaban: (a) — pemilik produk, 2026-12-31.

## Q-179 · ANSWERED · 2027-01-01
- Tugas: F2-09.3; memengaruhi F2-09.4 (`enforce`, E2E alur 7)
- Dokumen: PRD 3.2, 3.9 ("pembatasan baru hanya berlaku setelah sekolah mengubah pengaturannya"), PRC-13, NTF-04, NTF-05, NTF-06 ("dengan PRC-13, hanya ke pengawas ujian/ruang terkait"); BE §11.3 (kanal `staff` untuk semua peran staf aktif); ADR-0032 (hak lonceng; syarat cakupan ditambah di F2-09.3), ADR-0033 (penerima event perlu dibatasi), ADR-0034, ADR-0035
- Pertanyaan: (1) Siapa penerima kartu notifikasi dan isi lonceng: hanya staf yang boleh mengawasi siswa itu, atau tetap semua staf selama sekolah belum memilih `assigned_only`? (2) Apakah kejadian tetap tampil di lonceng pengawas setelah jam penugasannya berakhir? (3) Apakah pengawas satu ruang atau satu sesi menerima *Tindakan Sistem*, yang jumlahnya mencakup seluruh ujian?
- Fakta:
  - Sekarang semua staf menerima semuanya, termasuk Guru dan Koordinator Kurikulum yang tidak memegang `exams:monitor`. Mereka tidak dapat membuka Live Monitoring, sehingga kartu dan loncengnya tampil tanpa tautan.
  - Akun `pengawas` v1.6 dimigrasikan menjadi Guru + Proktor bercakupan tenant (PRD 3.9), sehingga tetap memegang `exams:monitor`.
  - Kejadian perangkat siswa yang tidak punya ujian hari itu tidak dapat dicocokkan dengan penugasan mana pun.
  - ABAC-05 dan ABAC-06 bermode `shadow` sampai F2-09.4, sehingga saringannya baru terasa oleh penugasan sekolah setelah `enforce`.
- Dampak bila salah: pengawas satu ruang melihat nama dan pelanggaran siswa ruang lain, atau sebaliknya staf kehilangan notifikasi yang biasa ia terima tanpa ada pengaturan yang diubah.
- Opsi yang terlihat:
  - (a) **Satu aturan: notifikasi mengikuti Live Monitoring.** Staf menerima kartu, dan melihat kejadiannya di lonceng, hanya bila saat itu ia boleh membuka Live Monitoring siswa tersebut.
    - Guru dan Koordinator Kurikulum tanpa peran pengawas tidak lagi menerima kartu dan lonceng, sejak sekarang. Mereka tetap melihat kejadiannya di Laporan Pelanggaran.
    - Setelah jam penugasan berakhir, kejadiannya hilang dari lonceng pengawas itu. Laporan Pelanggaran tetap terbuka (ADR-0035).
    - *Tindakan Sistem* hanya untuk staf yang mengawasi seluruh ujian. Pengawas ruang atau sesi melihat perubahan status siswanya di Live Monitoring.
    - Siswa tanpa ujian hari itu: hanya staf yang mengawasi seluruh sekolah; saat `assigned_only` ditegakkan, hanya Operator dan Admin Sekolah.
  - (b) Seperti (a), tetapi staf tanpa `exams:monitor` tetap menerima semuanya selama `proctor_scope = all_exams`, seperti sekarang. Penyaringan bagi mereka baru berlaku setelah `assigned_only` ditegakkan.
  - (c) Seperti (a), tetapi lonceng tetap menampilkan kejadian selama penugasannya masih ada, juga setelah jamnya berakhir, sampai dihapus setelah 30 hari. Tautannya ke Live Monitoring saat itu sudah tertutup.
- Catatan: di semua opsi, halaman pengawasan bagi penugasan ruang atau sesi hanya berisi siswanya (Q-177), dan langganan diperiksa ulang pada `ping` klien tiap 15 detik yang sudah ada, sehingga penugasan yang berakhir berhenti menerima event paling lama 15 detik kemudian. Cara menyaring event per ruang mengubah isi event internal, sehingga membutuhkan ADR-0036.
- Jawaban: (a) — pemilik produk, 2027-01-01.

## Q-180 · ANSWERED · 2027-01-01
- Tugas: F2-09.4; memengaruhi E2E alur 7, F2-10.1, dan pilot (syarat naik Tahap B)
- Dokumen: PRD 3.3 (`proctor_scope`), 3.8 ("minimal satu periode ujian" dalam `shadow` sebelum `enforce`; "Platform dapat mengembalikan satu kebijakan ke `shadow` untuk satu tenant tanpa deploy"), 3.9 (sekolah dapat beralih "kapan saja tanpa bantuan platform"), 9 (`GET/PUT /admin/settings`, `GET/PATCH /admin/access/policies`, `GET /admin/access/divergences`), SET-04, ABAC-04, bagian risiko ("Pengawas terkunci saat ujian berjalan"); FE §9, §19 alur 7; Q-083, Q-098, Q-172; ADR-0034, ADR-0035
- Pertanyaan: (1) Saat Admin Sekolah memilih `assigned_only`, apakah pengawas tanpa penugasan langsung ditolak, atau dicatat dulu sampai admin menegakkannya? (2) Di mana `proctor_scope` diubah, dan dengan izin apa? (3) Lewat apa platform mengembalikan kebijakan ke `shadow`?
- Fakta:
  - Alur 7 berbunyi "mengubah `proctor_scope` ke `assigned_only` → pengawas tanpa penugasan kehilangan akses", tetapi dengan ABAC-05 bermode bawaan `shadow` tidak ada yang ditolak (PRD 3.8, ADR-0034).
  - Selama `all_exams`, ABAC-05 tidak menghasilkan divergensi. Masa percobaannya baru ada setelah `assigned_only` dipilih.
  - Semua pengawas hasil migrasi v1.6 bercakupan seluruh sekolah. Bila langsung ditegakkan, semuanya kehilangan Live Monitoring saat itu juga, termasuk di tengah ujian.
  - `PATCH /admin/access/policies/{id}` sudah ada (`access:manage`) tetapi belum dipakai layar. Platform tidak dapat memakainya lewat impersonasi, karena ABAC-04 menolak `access:manage`. PRD 9 tidak punya rute platform untuk ini.
- Dampak bila salah: sekolah mengunci pengawasnya di tengah ujian, atau mengira pembatasan sudah berlaku padahal baru dicatat.
- Opsi yang terlihat:
  - (a) **Dua langkah, di tab *Kebijakan* halaman *Kontrol Akses*.**
    - **Langkah 1, pilih cakupan.** Kartu *Cakupan pengawas*: *Semua ujian* atau *Hanya yang ditugaskan*. Setelah dipilih, ABAC-05 tetap `shadow`: belum ada yang ditolak, dan kartunya menyatakan itu dengan jelas.
    - **Langkah 2, tegakkan.** Mode ABAC-05, 06, dan 07 dapat diubah per kebijakan. Menegakkan selalu meminta konfirmasi yang menampilkan divergensi terbaru kebijakan itu: siapa yang akan ditolak dan pada aksi apa. Mengembalikan ke `shadow` atau mematikan langsung berlaku.
    - **Masa percobaan** satu periode ujian dianjurkan di konfirmasi, tidak dipaksa sistem, karena PRD tidak menulis lamanya.
    - **Rute.** `proctor_scope` ditambahkan ke `GET/PUT /admin/settings` dengan izin `settings:security`, seperti Q-172. Mode memakai rute yang sudah ada. Keduanya hanya dipegang Admin Sekolah.
    - **Platform** memakai perintah baru `ezcbt-migrator policy-shadow <tenant> <kebijakan>`, yang hanya dapat mengembalikan ke `shadow` dan tercatat di audit.
    - **Alur 7** diuji dengan kedua langkah, lalu dikembalikan ke `shadow`.
  - (b) **Satu langkah.** Memilih *Hanya yang ditugaskan* langsung menegakkan ABAC-05, sesuai bunyi alur 7. Lebih sederhana, tetapi tanpa masa percobaan, sehingga bertentangan dengan PRD 3.8. Selebihnya seperti (a).
  - (c) Seperti (a), tetapi sistem menolak `enforce` sebelum kebijakan itu menjalani `shadow` selama jangka tertentu. Lamanya perlu ditentukan pemilik produk.
- Jawaban: (a) — pemilik produk, 2027-01-01.

## Q-181 · ANSWERED · 2027-01-02
- Tugas: F3-11.1; memengaruhi F3-11.3 (tombol *Buka Kunci* dan tanda akun terkunci) dan F3-09 (kode audit baru)
- Dokumen: PRD AUTH-02 ("buka kunci per akun, massal, dan untuk akun staf"), 9 (`POST /admin/users/unlock`, tanpa bentuk isi; kolom haknya kunci v1.x), 3.5 (ABAC-03); BE §8.5; katalog izin (`accounts:unlock`, dipegang Operator dan Admin Sekolah); Q-038 (aturan kunci), Q-142 (akun pemegang peran `is_locked` hanya diubah pemegang `access:manage`)
- Pertanyaan: (1) Akun siapa yang boleh dibuka Operator: semua, atau selain Operator dan Admin Sekolah? (2) Dari mana staf tahu akun mana yang terkunci? (3) Apa bentuk permintaan, batas jumlah, dan hasil untuk akun yang dilewati?
- Fakta:
  - v1.6 punya buka kunci satu akun dan banyak akun. Akun Operator dan Admin hanya dapat dibuka Admin. Daftar akun menampilkan tanda *Terkunci*, dan halaman Pengguna Sistem punya saringan *Terkunci*.
  - Di v2.0 kunci tidak tersimpan di baris akun. Hitungannya ada di Dragonfly per username, dengan cadangan `login_attempts` di PostgreSQL. `GET /admin/students` dan `GET /admin/system-users` belum menyebut akun yang terkunci.
  - Kunci berakhir sendiri setelah 15 menit. Membukanya memberi lima percobaan baru, tidak mengubah password.
  - `accounts:unlock` termasuk penulisan, sehingga ditolak saat sekolah ditangguhkan (ABAC-03).
- Dampak bila salah: Operator dapat membuka kunci yang melindungi akun Admin Sekolah dari tebakan password; atau staf tidak tahu siapa yang terkunci, sehingga buka kunci massal tidak dapat dipakai.
- Opsi yang terlihat:
  - (a) **Seperti v1.6, dengan satu rute.**
    - **Hak.** `accounts:unlock` membuka akun siswa dan staf. Akun pemegang peran `is_locked` (Operator dan Admin Sekolah) juga butuh `access:manage`, sama dengan Q-142.
    - **Permintaan.** `{user_ids: [...]}`, 1–200 akun, untuk satu maupun banyak. Jawabannya `{processed, skipped}` seperti tindakan massal lain, dengan alasan `not_found`, `forbidden`, atau `not_locked`. Kiriman ulang aman tanpa `Idempotency-Key`, karena akun yang sudah terbuka hanya dilewati.
    - **Efek.** Hitungan dihapus di Dragonfly dan di `login_attempts`, sehingga akun langsung dapat login. Setiap akun yang dibuka dicatat di audit dengan pelakunya.
    - **Tanda terkunci.** `GET /admin/students` dan `GET /admin/system-users` menambah `login_locked` per akun dan saringan `login_locked=true`.
  - (b) Seperti (a), tetapi pemegang `accounts:unlock` boleh membuka semua akun, termasuk Admin Sekolah. Sekolah dengan satu admin tidak perlu menunggu 15 menit, tetapi perlindungan akun admin bergantung pada Operator.
  - (c) Seperti (a), tanpa saringan `login_locked=true`. Lebih kecil, tetapi staf harus mencari akun yang terkunci satu per satu di setiap halaman daftar.
- Catatan: di semua opsi, Admin Sekolah yang terkunci sendirian tetap menunggu 15 menit kecuali ada pemegang hak lain yang dapat masuk.
- Jawaban: (a) — pemilik produk, 2027-01-02.

## Q-182 · ANSWERED · 2027-01-02
- Tugas: F3-11.2; memengaruhi F3-11.3 (isi dialog *Buat Password Baru*) dan F3-06.6 (cetak Kartu Login)
- Dokumen: PRD AUTH-10 ("password lama langsung tidak berlaku"), AUTH-04, AUTH-07, 9 (`POST /admin/students/credentials/reset`, tanpa bentuk isi; `Idempotency-Key` wajib pada aksi massal); BE §8.4, §8.6; katalog izin (`credentials:reset`, cakupan tenant atau kelas); Q-114 (password tidak pernah ada di respons), Q-142 (mengganti password staf mencabut semua sesinya), Q-181 (bentuk aksi massal akun)
- Pertanyaan: (1) Apa yang terjadi pada sesi siswa yang sedang aktif saat passwordnya diganti, termasuk siswa yang sedang ujian? (2) Apa bentuk permintaan, batas jumlah, dan hasil untuk siswa yang dilewati?
- Fakta:
  - v1.6 hanya mengganti password. Sesi yang sudah terbuka tetap berjalan, juga saat ujian. Password baru tampil sekali di respons, dan paling banyak 3.000 siswa per permintaan.
  - Di v2.0 mengganti password staf mencabut semua sesinya. Import siswa yang mengganti password belum mencabut sesi.
  - Satu sesi siswa dapat bertahan sampai 7 hari. Orang yang masuk dengan password lama tetap di dalam selama sesinya tidak dicabut.
  - Mencabut sesi siswa juga melepas perangkat ujiannya, sama dengan *Keluarkan sesi lama*. Status ujian dan jawaban yang sudah tersimpan tidak berubah, tetapi siswa harus masuk lagi dengan password baru.
  - Password baru hanya dapat dibaca lewat `credentials:decrypt` (F3-06.3, belum dibuat), bukan dari respons rute ini (Q-114).
- Dampak bila salah: satu klik massal saat ujian mengeluarkan satu kelas yang belum memegang password baru; atau orang yang memakai akun siswa dengan password lama tetap masuk berhari-hari.
- Opsi yang terlihat:
  - (a) **Sesi berakhir, kecuali siswa yang sedang ujian.**
    - **Sesi.** Semua sesi siswa dicabut. Siswa dengan ujian berstatus berlangsung atau diblokir (batas yang sama dengan AUTH-04) tetap masuk, tetapi password lamanya ditolak pada login berikutnya. Pengawas tetap dapat memakai *Keluarkan sesi lama* untuk siswa itu.
    - **Permintaan.** `{student_ids: [...]}`, 1–200 siswa, untuk satu maupun banyak, dengan `Idempotency-Key` wajib: kiriman ulang dengan kunci yang sama tidak membuat password lagi. Password selalu dibuat server dengan aturan Q-114.
    - **Hasil.** `{processed, skipped, sessions_kept}`. Alasan `skipped`: `not_found` atau `forbidden` (misalnya di luar kelas cakupannya). `sessions_kept` berisi siswa di `processed` yang sesinya dibiarkan karena sedang ujian. Password tidak ada di respons.
    - **Kunci login.** Tidak dibuka. Itu tetap lewat *Buka Kunci* dengan `accounts:unlock` (Q-181).
    - **Audit.** Satu catatan per siswa dengan kode `credentials:reset`, tanpa password.
  - (b) Seperti (a), tetapi sesi siswa yang sedang ujian juga dicabut, tanpa `sessions_kept`. Aturannya paling sederhana dan paling ketat, tetapi siswa yang sedang ujian terhenti sampai menerima password barunya.
  - (c) Seperti (a), tetapi tidak ada sesi yang dicabut, tanpa `sessions_kept`. Sama dengan v1.6, tetapi orang yang masih masuk dengan password lama dapat bertahan sampai 7 hari.
- Catatan: di semua opsi, siswa belum dapat diberi tahu password barunya lewat aplikasi sampai F3-06.3 selesai. Import siswa yang mengganti password tidak diubah di tugas ini.
- Jawaban: (a) — pemilik produk, 2027-01-02.

## Q-183 · ANSWERED · 2027-01-02
- Tugas: F3-06.3; memengaruhi F3-06.6 (cetak Kartu Login) dan F3-11.3 (peringatan "belum bisa dilihat" di dialog *Buat Password Baru*)
- Dokumen: PRD ADM-01, ADM-03, ADM-05, AUTH-10, 3.3 (`credentials:decrypt`, izin terkunci), ABAC-04, 8, 9 (**rute tidak ada**), 10.2; BE §8.6 ("setiap dekripsi menulis `audit_logs`: siapa, berapa siswa, untuk kelas apa"), §9.9; FE §13 ("memanggil endpoint dekripsi"); katalog izin (cakupan tenant atau kelas); Q-114, Q-176, Q-182
- Pertanyaan: (1) Apa rute dan bentuk isi untuk membuka password Kartu Login? (2) Apa yang dicatat di audit untuk setiap pembukaan?
- Fakta:
  - BE §8.6 dan FE §13 menyebut use case dan endpoint ini, tetapi nama rute, isi permintaan, batas jumlah, dan jawabannya tidak tertulis.
  - Kartu dicetak untuk banyak kelas sekaligus, per kelas atau per ruang (ADM-03, ADM-05). Satu ruang dapat berisi siswa dari beberapa kelas.
  - v1.6 menyimpan password sebagai teks biasa dan mengirimnya bersama daftar siswa, sehingga bentuk lamanya tidak dapat dipakai.
  - Aksi massal akun lain memakai `{student_ids: [...]}`, 1–200 siswa, dengan hasil per siswa (Q-181, Q-182).
  - `credentials:decrypt` adalah izin terkunci: setiap keputusan yang mengizinkannya tercatat per siswa di `authz_decision_logs` (PRD 3.6), terpisah dari `audit_logs`.
  - Kebijakan ABAC-04 yang menolak izin ini saat impersonasi sudah ada. ABAC-08 (MFA) baru berlaku di Tahap C.
- Dampak bila salah: password siswa tersimpan di cache browser atau log; satu panggilan membuka password seluruh sekolah; atau pembukaan password tidak dapat ditelusuri.
- Opsi yang terlihat:
  - (a) **Rute sendiri dengan daftar siswa.**
    - **Permintaan.** `POST /admin/students/credentials/reveal` dengan `{student_ids: [...]}`, 1–200 siswa, izin `credentials:decrypt`. Dipakai `POST` agar daftar siswa tidak ada di URL dan jawabannya tidak disimpan cache. Tanpa `Idempotency-Key`, karena tidak ada data siswa yang berubah. Kelas yang lebih besar atau banyak kelas dikirim per 200 siswa.
    - **Jawaban.** `{credentials: [{student_id, password}], skipped: [{id, reason}]}` dengan `Cache-Control: no-store`. Alasan `skipped`: `not_found`, `forbidden` (misalnya di luar kelas cakupannya), atau `unreadable` (data terenkripsinya rusak). Siswa yang dilewati tidak menggagalkan yang lain.
    - **Impersonasi.** Seluruh permintaan ditolak 403.
    - **Audit.** Satu catatan per kelas untuk setiap permintaan, dengan kode `credentials:decrypt`, kelasnya, dan jumlah siswa yang passwordnya dibuka. Tanpa password. Catatan ditulis lebih dulu; bila gagal, password tidak dikirim.
  - (b) **Rute per kelas.** `POST /admin/classes/:id/credentials/reveal` tanpa isi; server membuka password semua siswa kelas itu. Audit, impersonasi, dan `no-store` seperti (a). Lebih sederhana untuk cetak per kelas, tetapi cetak per ruang atau satu siswa ikut membuka password siswa lain yang tidak dicetak.
  - (c) **Digabung ke data cetak F3-06.1.** Password ikut di jawaban data cetak bila pemanggil punya `credentials:decrypt`. Hanya satu panggilan, tetapi rute yang juga dipakai Guru dan Pengawas jadi membawa password, dan tugas ini harus menunggu F3-06.1.
- Catatan: di semua opsi, tugas ini hanya menambah rute di server. Password baru terlihat di aplikasi setelah halaman cetak Kartu Login (F3-06.6) selesai, dan itu menunggu F3-08.1, F3-06.1, dan F3-06.4.
- Jawaban: (a) — pemilik produk, 2027-01-02.

## Q-184 · ANSWERED · 2027-01-02
- Tugas: F3-08.1; memengaruhi F3-06.1 (kop dan data cetak), F3-08.3 (halaman *Profil Sekolah*), SET-07 (logo login)
- Dokumen: PRD SET-01, ADM-06, ADM-07, SEC-006, 9 (hanya `GET /admin/school-profile` dan `GET/PUT /admin/settings`; **rute ubah profil dan unggah gambar tidak ada**); BE §14 (kategori `media`, `signatures`); skema `tenants` dan `tenant_settings` (tidak ada kolom alamat, kota, telepon, kepala sekolah, logo); Q-033, Q-121
- Pertanyaan: (1) Apa rute untuk membaca dan mengubah profil serta mengunggah logo dan tanda tangan? (2) Apa isi dan batas tiap isian? (3) Apakah Admin Sekolah boleh mengubah nama sekolah? (4) Format dan ukuran gambar apa yang diterima?
- Fakta:
  - SET-01 menyebut nama, logo, alamat, kota, telepon, nama dan NIP kepala sekolah, serta tanda tangan atau stempel. Batas panjang dan isian wajib tidak tertulis.
  - v1.6 juga menyimpan kecamatan, provinsi, email, dan situs web. Gambarnya PNG, JPG, atau WEBP, paling besar 2 MB; logo juga boleh SVG. SVG ditolak di v2.0 (SEC-006).
  - Nama sekolah ada di `tenants.name` dan hanya bisa diubah dari konsol platform. Tabel itu tidak punya RLS, jadi aplikasi sekolah sengaja hanya diberi hak baca.
  - `POST /admin/media` butuh izin membuat soal dan menerima berkas sampai 100 MB, termasuk audio dan video.
  - Foto siswa paling besar 2 MB (Q-121). Gambar dibuka lewat URL bertanda tangan yang berlaku 60 menit dan hanya di host sekolah pemiliknya (BE §14).
  - `settings:update` adalah izin sensitif, terpisah dari `settings:security`.
- Dampak bila salah: tanda tangan kepala sekolah terbaca pihak yang tidak berhak; dokumen resmi tercetak dengan nama sekolah yang salah; atau hak ubah tabel `tenants` membuka jalan mengubah data sekolah lain.
- Opsi yang terlihat:
  - (a) **Rute profil sendiri; nama untuk dokumen dapat diubah sekolah.**
    - **Rute.** `GET` dan `PUT /admin/settings/school-profile`, dengan izin `settings:view` dan `settings:update`. Gambar lewat `PUT` dan `DELETE /admin/settings/school-profile/logo` serta `/signature`, satu berkas per permintaan, izin `settings:update`. `GET /admin/school-profile` yang terbatas tetap dikerjakan di F3-06.1.
    - **Isian.** Nama sekolah (wajib, 1–200 karakter), alamat (sampai 300), kota (sampai 100), telepon (sampai 30), nama kepala sekolah (sampai 150), dan NIP (sampai 30, teks bebas karena sekolah swasta bisa memakai nomor lain). Selain nama sekolah, semua boleh kosong. Isian v1.6 yang tidak ada di SET-01 tidak dibawa.
    - **Nama sekolah.** Nama di profil dipakai di kop dokumen cetak dan Excel berkop (RES-07); nilai awalnya nama yang terdaftar di platform. Nama terdaftar itu, yang tampil di halaman login dan konsol, tidak ikut berubah.
    - **Gambar.** PNG, JPG, atau WEBP, paling besar 2 MB, diperiksa dari isi berkas. Logo disimpan di kategori `media`, tanda tangan di `signatures`. Gambar lama ditandai terhapus saat diganti.
    - **Audit.** Kode `settings:update`, dengan nilai lama dan baru untuk teks; untuk gambar hanya dicatat diganti atau dihapus.
    - **Logo login.** `logo_url` di `bootstrap` tetap `null`; logo di halaman login dikerjakan bersama SET-07.
  - (b) **Seperti (a), tetapi nama sekolah hanya bisa dibaca.** Kop selalu memakai nama yang terdaftar di platform. Hanya ada satu nama, tetapi salah ketik di kop harus diperbaiki lewat admin platform, dan "nama" di SET-01 tidak dapat diubah sekolah.
  - (c) **Digabung ke `GET/PUT /admin/settings`, gambar lewat `POST /admin/media`.** Tanpa rute baru, tetapi pengunggah logo harus punya izin membuat soal, batasnya 100 MB, tanda tangan tersimpan bersama media soal, dan rute yang sama butuh dua izin berbeda.
- Jawaban: (a) — pemilik produk, 2027-01-02.
