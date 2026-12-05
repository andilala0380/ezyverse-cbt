# ARCHITECTURE-BACKEND.md — Ezyverse CBT v2.0

Versi dokumen: 1.2 · 5 Des 2026
Status: kontrak arsitektur backend. Perubahan hanya lewat ADR (lihat AGENT.md §4.3).
Rujukan utama: PRD — Ezyverse CBT Multi-Tenant (Rust Edition), bagian 3–14.

Penanda dalam dokumen ini:

- **[ADR-S0x]**: keputusan yang hasil akhirnya ditetapkan oleh spike S-0x di TASKLIST.md. Sampai ADR-nya `Accepted`, pilihan yang tertulis di sini adalah rencana default.
- **[Q-xxx]**: pertanyaan terbuka yang tercatat di `docs/QUESTIONS.md`. Bagian yang bergantung padanya tidak boleh dikerjakan sebelum terjawab.

---

## 1. Ringkasan

Backend Ezyverse CBT adalah **modular monolith** Rust ber-Clean Architecture yang menghasilkan tiga binary:

| Binary | Tugas | Skala |
| --- | --- | --- |
| `ezcbt-api` | REST `/api/v1` + gateway WebSocket `/ws` | Stateless, N instance |
| `ezcbt-worker` | Job latar: auto-submit, koreksi AI, import/export, retensi, pemeliharaan partisi | 1–N instance (job aman dijalankan paralel) |
| `ezcbt-migrator` | Migrasi skema, sinkronisasi katalog izin, ETL dari v1.6 | Dijalankan sekali per deploy |

Prinsip yang tidak dapat ditawar:

1. **PostgreSQL adalah satu-satunya sumber kebenaran.** DragonflyDB hanya untuk data sementara (sesi, presence, rate limit, cache izin) dan penyebaran event.
2. **Isolasi tenant berlapis:** tipe `TenantId` di kode, RLS `FORCE` di database, prefix kunci di Dragonfly dan object storage.
3. **Default tolak** untuk otorisasi; `forbid` selalu menang.
4. **Waktu otoritatif server** untuk semua aturan ujian, dalam zona waktu tenant.
5. **Tulis dulu, siarkan kemudian:** event realtime hanya dikirim setelah transaksi commit.

---

## 2. Struktur workspace

### 2.1 Crate

```text
ezcbt/
  Cargo.toml                 workspace
  crates/
    domain/                  entitas, value object, aturan bisnis murni, katalog izin
    application/             use case (command/query), port (trait), DTO internal
    infrastructure/          adapter: postgres, dragonfly, s3, cedar, ai, email
    api/                     axum: router, extractor, handler, DTO HTTP, gateway WS
    worker/                  runner job + jadwal berulang
    migrator/                migrasi, sinkronisasi katalog, ETL v1.6
    shared/                  error dasar, ID, Clock, konfigurasi, util waktu zona tenant
  bins/
    ezcbt-api/  ezcbt-worker/  ezcbt-migrator/   main.rs tipis, hanya merakit dependensi
  migrations/                file SQL berversi (sqlx)
  policies/                  skema dan kebijakan Cedar (.cedarschema, .cedar)
  tests/
    isolation/  authz/  parity/  api_contract/
  xtask/                     perintah pemeriksaan proyek (check-layers, check-routes, gen-openapi)
  frontend/                  lihat ARCHITECTURE-FRONTEND.md
```

### 2.2 Aturan dependensi

```text
shared  ←  domain  ←  application  ←  infrastructure
                                   ←  api
                                   ←  worker
                                   ←  migrator
```

- `domain` hanya boleh bergantung pada `shared` dan crate murni (lihat §3). Tidak ada I/O, tidak ada `sqlx`, `axum`, `tokio`, atau `fred`.
- `application` bergantung pada `domain` dan mendefinisikan port sebagai trait. Tidak boleh mengimpor `infrastructure`, `api`, atau framework.
- `infrastructure` mengimplementasikan port. `api`, `worker`, dan `migrator` merakit adapter ke use case.
- `cargo xtask check-layers` membaca `cargo metadata` dan gagal bila aturan di atas dilanggar. Dijalankan di CI.

### 2.3 xtask

| Perintah | Fungsi |
| --- | --- |
| `cargo xtask check-layers` | Memeriksa aturan dependensi §2.2 |
| `cargo xtask check-routes` | Memastikan setiap rute terdaftar lewat registri rute dengan izin atau `public` (§9.9) |
| `cargo xtask gen-openapi` | Menulis `openapi.json` dari anotasi utoipa |
| `cargo xtask check-cedar` | Memvalidasi `policies/*.cedar` terhadap `policies/schema.cedarschema` |
| `cargo xtask isolation-list` | Mencetak tabel tenant yang belum masuk suite isolasi (harus kosong) |

---

## 3. Toolchain dan dependensi

Rust stable terbaru saat F0-01, edition 2024. Versi dikunci di `Cargo.lock`; pembaruan minor lewat PR terjadwal bulanan.

| Kebutuhan | Crate | Catatan |
| --- | --- | --- |
| Runtime async | `tokio` | Multi-thread |
| Web & WebSocket | `axum` 0.8.x, `tower`, `tower-http` | Terbaru saat dokumen ditulis: 0.8.9 |
| Database | `sqlx` (fitur `postgres`, `uuid`, `time`, `json`, `migrate`) | Mode offline (`.sqlx/` di-commit) |
| Dragonfly (protokol Redis) | `fred` | Pub/sub, pipeline, skrip Lua. Kompatibilitas dengan Dragonfly diverifikasi di **[ADR-S02]** |
| Serialisasi | `serde`, `serde_json` | |
| Validasi input | `validator` | Di DTO lapisan `api` |
| OpenAPI | `utoipa` | |
| JWT | `jsonwebtoken` | HS256 sesuai PRD 10.2 |
| Hash password | `argon2` (argon2id), `bcrypt` (verifikasi hash v1.6 saja) | |
| Enkripsi | `aes-gcm`, `rand` | Envelope encryption (§8.6) |
| Kebijakan | `cedar-policy` 4.15.x | §9.6; diverifikasi di ADR-0009 (ADR-S05) |
| ID | `uuid` (fitur `v7`, `v4`) | |
| Waktu | `time`, `time-tz` | Zona waktu tenant |
| HTTP klien | `reqwest` (rustls) | Penyedia AI |
| Object storage | `aws-sdk-s3` atau `rust-s3` | Dipilih di **[ADR-S04]** |
| Excel | `calamine` (baca), `rust_xlsxwriter` (tulis) | |
| Deteksi tipe file | `infer` | Magic bytes |
| Observability | `tracing`, `tracing-subscriber`, `tracing-opentelemetry`, `opentelemetry-otlp`, `metrics`, `metrics-exporter-prometheus` | |
| Galat | `thiserror` (library), `anyhow` hanya di `bins/` dan `xtask` | |
| Tes | `testcontainers`, `proptest`, `insta`, `wiremock` | |

Dependensi di luar tabel ini memerlukan ADR.

---

## 4. Konfigurasi

Semua konfigurasi dibaca dari variabel lingkungan saat startup oleh `shared::config`. Nilai wajib yang kosong menghentikan proses dengan pesan yang jelas. Angka yang berlabel *usulan* di PRD hanya menjadi **nilai bawaan** konfigurasi, bukan konstanta di kode.

| Variabel | Wajib | Bawaan | Keterangan |
| --- | --- | --- | --- |
| `EZCBT_ENV` | ya | | `development` \| `staging` \| `production` |
| `DATABASE_URL` | ya | | Role `ezcbt_app` (§5.1) lewat PgBouncer |
| `DATABASE_PLATFORM_URL` | ya | | Role `ezcbt_platform` |
| `DATABASE_WORKER_QUEUE_URL` | worker | | Role `ezcbt_worker` |
| `DATABASE_MIGRATOR_URL` | migrator | | Role `ezcbt_migrator`, koneksi langsung (tanpa PgBouncer) |
| `DB_MAX_CONNECTIONS` | | `50` | Per proses |
| `DB_MIN_CONNECTIONS` | | `5` | |
| `DRAGONFLY_URL` | ya | | |
| `S3_ENDPOINT`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY`, `S3_REGION` | ya | | Object storage swakelola |
| `JWT_ACCESS_SECRET`, `JWT_REFRESH_SECRET` | ya | | ≥ 32 karakter, berbeda satu sama lain (PRD 10.2) |
| `JWT_ACCESS_TTL_SECS` | | `43200` | 12 jam (PRD AUTH-09) |
| `JWT_REFRESH_TTL_SECS` | | `604800` | 7 hari |
| `EZCBT_KEK_CURRENT` | ya | | Kunci induk enkripsi, 32 byte base64 (§8.6) |
| `MEDIA_URL_SECRET` | ya | | Kunci HMAC URL media bertanda tangan (§14), ≥ 32 byte |
| `EZCBT_KEK_<versi>` | | | Kunci induk versi lama, untuk rotasi |
| `PLATFORM_BASE_DOMAINS` | ya | `goschool.id,ezyverse.id` | Domain induk subdomain tenant |
| `PLATFORM_PRIMARY_DOMAIN` | ya | `goschool.id` | Halaman pendaftaran mandiri |
| `PLATFORM_CONSOLE_HOST` | ya | | Host konsol platform **[Q-002]** |
| `AI_PLATFORM_GEMINI_KEY`, `AI_PLATFORM_OPENAI_KEY`, `AI_PLATFORM_ANTHROPIC_KEY` | | | Kunci kuota platform (PRD 4.5) |
| `SMTP_*` | ya (F4) | | Verifikasi email pendaftaran **[Q-003]** |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | | | |
| `WS_OUTBOUND_QUEUE` | | `256` | Usulan PRD 7.4 |
| `TENANT_HOST_CACHE_TTL_SECS` | | `300` | PRD 4.3 |

Pengaturan **per tenant** (zona waktu, batas strike, toleransi, `auto_submit_expired`, `proctor_scope`, parameter kebijakan) tidak memakai variabel lingkungan; disimpan di `tenant_settings` dan dibaca lewat `TenantSettingsPort` dengan cache.

---

## 5. Multi-tenancy

### 5.1 Role database

| Role | Login | Hak | Dipakai oleh |
| --- | --- | --- | --- |
| `ezcbt_owner` | tidak | Pemilik skema dan semua tabel | — |
| `ezcbt_migrator` | ya | Anggota `ezcbt_owner`; DDL | `ezcbt-migrator` |
| `ezcbt_app` | ya | DML pada tabel tenant; `SELECT` pada `tenants`, `tenant_domains`, `plans`; **NOBYPASSRLS**; bukan pemilik | `ezcbt-api`, `ezcbt-worker` (pekerjaan tenant) |
| `ezcbt_platform` | ya | DML pada tabel platform; `SELECT` agregat lewat kebijakan RLS khusus (§5.5) | Rute `/platform` |
| `ezcbt_worker` | ya | DML hanya pada tabel `jobs` dan `job_schedules` | Antrean job (§12) |

Aplikasi **tidak pernah** terhubung sebagai `ezcbt_owner` atau `postgres`. Pelajaran v1.2.0: tabel yang dibuat oleh user lain menyebabkan login gagal; karena itu semua DDL hanya lewat `ezcbt_migrator`, dan migrator menetapkan `ALTER DEFAULT PRIVILEGES`.

### 5.2 Resolusi tenant

Middleware `TenantResolver` (lapisan `api`), urutan per request:

1. Ambil host dari header `Host` (dinormalisasi: huruf kecil, tanpa port).
2. Bila host = `PLATFORM_CONSOLE_HOST` → konteks platform (tanpa tenant).
3. Bila host = `PLATFORM_PRIMARY_DOMAIN` → konteks publik pendaftaran.
4. Selain itu: cari di cache Dragonfly `host:{host}` → `tenant_id`; bila tidak ada, cari di `tenant_domains` lalu isi cache (TTL `TENANT_HOST_CACHE_TTL_SECS`).
5. Host tidak dikenal → 404 dengan halaman netral (tidak membocorkan daftar tenant).
6. Bila request membawa JWT: klaim `tid` harus sama dengan tenant hasil resolusi; bila beda → 401 `tenant_mismatch`, tanpa query apa pun ke data tenant.
7. Bila status tenant `terminated` → 410; `suspended` → request diteruskan, dan kebijakan ABAC-03 yang membatasi.

`GET /api/v1/bootstrap` (publik) mengembalikan hasil resolusi untuk frontend: jenis host (`tenant` | `platform` | `signup`), nama dan logo tenant, zona waktu, bahasa bawaan, warna aksen, dan versi build. Tidak memuat data pribadi apa pun.

Hasilnya disisipkan sebagai `Extension<TenantCtx>`:

```rust
pub struct TenantCtx {
    pub tenant_id: TenantId,
    pub status: TenantStatus,
    pub timezone: time_tz::Tz,
    pub settings_version: u64,
}
```

### 5.3 Row-Level Security

Setiap tabel tenant mengikuti templat ini (dibuat lewat helper migrasi `tenant_table!` atau salinan SQL yang sama persis):

```sql
CREATE TABLE exam_participants (
    tenant_id  uuid NOT NULL REFERENCES tenants(id),
    id         uuid NOT NULL,
    exam_id    uuid NOT NULL,
    -- ...
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, exam_id) REFERENCES exams (tenant_id, id)
);

ALTER TABLE exam_participants ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_participants FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_participants
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
```

Catatan wajib:

- `NULLIF(..., '')` diperlukan karena setelah transaksi berakhir, variabel kustom kembali ke string kosong, dan `''::uuid` akan menghasilkan galat, bukan nol baris.
- Primary key dan foreign key selalu **komposit dengan `tenant_id`**, sehingga baris tidak dapat menunjuk ke baris tenant lain meski ada bug di kode.
- Indeks diawali `tenant_id`.

### 5.4 `TenantTx`

Satu-satunya cara use case menyentuh data tenant:

```rust
pub struct TenantTx<'c> {
    tx: sqlx::Transaction<'c, sqlx::Postgres>,
    tenant_id: TenantId,
    outbox: Vec<OutboundEvent>,   // §11.6
}

impl PgTenantUnitOfWork {
    pub async fn begin(&self, tenant: TenantId) -> Result<TenantTx<'_>, InfraError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
            .bind(tenant.to_string())
            .execute(&mut *tx)
            .await?;
        Ok(TenantTx { tx, tenant_id: tenant, outbox: Vec::new() })
    }
}
```

- `set_config(…, true)` berlaku hanya untuk transaksi itu, sehingga aman dengan PgBouncer mode transaksi (§5.6). `SET LOCAL` tidak dipakai karena tidak menerima parameter bind.
- Repository menerima `&mut TenantTx` dan **juga** menyertakan `tenant_id` di setiap `WHERE` (lapis kedua; RLS tetap pagar terakhir).
- Query baca tunggal yang tidak butuh transaksi eksplisit tetap dibungkus `TenantTx` (biaya satu round trip `set_config` diterima demi keseragaman). Optimasi hanya lewat ADR.
- Pool `ezcbt_app` tidak diekspos di luar `infrastructure::postgres`; tipe `PgPool` tidak boleh muncul di `api` atau `application` (diperiksa `check-layers`).

### 5.5 Tabel platform

Tabel tanpa `tenant_id` sebagai batas isolasi: `organizations`, `tenants`, `tenant_domains`, `plans`, `subscriptions`, `platform_users`, `platform_audit_logs`, `impersonation_sessions`, `permissions` (katalog global), `jobs`, `job_schedules`.

- Diakses lewat `PlatformUnitOfWork` dengan role `ezcbt_platform` (kecuali `jobs`, lewat `ezcbt_worker`).
- `ezcbt_platform` membaca data tenant hanya lewat kebijakan RLS eksplisit yang terbatas pada tabel agregat:

```sql
CREATE POLICY platform_read_usage ON tenant_usage_daily
    FOR SELECT TO ezcbt_platform USING (true);
```

- Impersonasi oleh Support **tidak** memakai `ezcbt_platform`; sesi impersonasi memakai `ezcbt_app` dengan konteks tenant biasa dan peran aktif `Support` (PRD 3.4, DSD).

Kolom penting `tenants`: `id`, `slug` (unik), `npsn` (unik, wajib), `name`, `status` (`trial|active|suspended|terminated`), `timezone`, `education_level`, `plan_id`, `organization_id` (nullable), `dek_wrapped`, `dek_kek_version`, `external_refs jsonb` (§5.7), `authz_epoch bigint`, `created_at`.

### 5.6 PgBouncer

- Mode **transaction pooling** di setiap host aplikasi.
- Larangan yang mengikuti: tidak ada `SET` tingkat sesi, tidak ada prepared statement bernama yang bergantung pada sesi (sqlx dikonfigurasi sesuai hasil **[ADR-S01]**), tidak ada `LISTEN/NOTIFY` lewat PgBouncer, advisory lock hanya varian `pg_try_advisory_xact_lock`.
- `ezcbt-migrator` terhubung langsung ke PostgreSQL, tidak lewat PgBouncer.

### 5.7 Jalur integrasi dengan SIM Sekolah

Keputusan PRD: registri tenant dan akun **terpisah**, jalur SSO disiapkan.

- `tenants.npsn` unik dan wajib, menjadi kunci pemetaan antar-produk.
- `tenants.external_refs jsonb` menampung ID tenant di produk lain (`{"sim_sekolah": "<uuid>"}`), kosong saat GA.
- `users.idp_issuer` dan `users.idp_subject` (nullable, unik per `(tenant_id, idp_issuer, idp_subject)`) disiapkan untuk login OIDC di masa depan.
- Autentikasi melewati port `IdentityProvider` di `application`; implementasi GA satu-satunya adalah `LocalPasswordProvider`. Menambah penyedia OIDC tidak mengubah skema atau use case lain.
- Tidak ada panggilan jaringan ke SIM Sekolah di v2.0.

### 5.8 Uji isolasi

`tests/isolation` membuat dua tenant (A dan B) dengan data di setiap tabel tenant, lalu untuk **setiap rute tenant**:

1. Token A ke host A, akses sumber daya B lewat ID → harus 404 atau 403, tanpa data B di respons.
2. Token A ke host B → 401 `tenant_mismatch`.
3. Langganan WebSocket A ke kanal B → ditolak.
4. Query langsung sebagai `ezcbt_app` tanpa `set_config` → 0 baris di setiap tabel tenant.

`cargo xtask isolation-list` gagal bila ada tabel ber-`tenant_id` yang tidak tercakup.

---

## 6. Lapisan dan pola kode

### 6.1 `domain`

- Entitas dan value object dengan konstruktor yang memvalidasi (`ExamDuration::new(minutes) -> Result<…>`).
- Tipe ID newtype: `TenantId`, `UserId`, `ExamId`, `ParticipantId`, … (dibangun di atas `uuid::Uuid`, tidak bisa saling tertukar).
- Mesin status peserta, perhitungan waktu ujian, penilaian, dan validasi soal adalah fungsi murni.
- Galat domain: `enum DomainError` per agregat, tanpa detail HTTP.

### 6.2 `application`

- Satu use case = satu struct dengan method `execute`. Command mengubah data; query hanya membaca.
- Port (trait), antara lain: `UnitOfWork`, `ExamRepository`, `ParticipantRepository`, `AnswerRepository`, `EventPublisher`, `Clock`, `IdGenerator`, `Authorizer`, `ObjectStorage`, `AiGrader`, `IdentityProvider`, `PasswordHasher`, `CardPasswordCipher`, `RateLimiter`, `SessionRegistry`, `JobQueue`, `TenantSettingsPort`, `AuditLog`.
- Use case menerima `Principal` (hasil autentikasi) dan memanggil `Authorizer` untuk keputusan yang bergantung pada atribut sumber daya (misalnya kepemilikan) setelah sumber daya dimuat.

```rust
pub struct ExtendTime<P: Ports> { ports: P }

impl<P: Ports> ExtendTime<P> {
    pub async fn execute(&self, who: &Principal, cmd: ExtendTimeCmd) -> Result<ExtendTimeOut, AppError> {
        let mut tx = self.ports.uow().begin(who.tenant_id).await?;
        let exam = self.ports.exams().get(&mut tx, cmd.exam_id).await?.ok_or(AppError::not_found("exam"))?;
        let targets = self.ports.participants().load_for_extension(&mut tx, &exam, &cmd.target).await?;
        for p in &targets {
            self.ports.authz().authorize(who, Action::ParticipantsExtendTime, &Resource::participant(&exam, p)).await?;
        }
        let ext = domain::exam_time::extension(cmd.minutes, cmd.reason, self.ports.clock().now())?;
        self.ports.participants().add_extension(&mut tx, &targets, &ext, who.user_id).await?;
        tx.emit(Event::TimeExtension { exam_id: exam.id, participants: ids(&targets), minutes: ext.minutes });
        tx.commit().await?;   // event dikirim setelah commit (§11.6)
        Ok(ExtendTimeOut { processed: ids(&targets), skipped: vec![] })
    }
}
```

### 6.3 `infrastructure`

- Satu modul per adapter: `postgres/`, `dragonfly/`, `storage/`, `cedar/`, `ai/`, `email/`, `crypto/`.
- Query SQL ditulis eksplisit dengan `sqlx::query_as!`. Tidak ada ORM.
- Adapter tidak mengandung aturan bisnis.

### 6.4 `api`

- Handler tipis: ekstrak → validasi DTO → panggil use case → petakan hasil ke DTO HTTP.
- Extractor wajib: `TenantCtx`, `Principal` (dari JWT + sesi), `Authorized<Perm>` (§9.9), `IdempotencyKey` (untuk rute yang mewajibkannya).
- DTO HTTP terpisah dari tipe domain dan diberi anotasi `utoipa::ToSchema`.
- DTO siswa (`/student/*`) berada di modul tersendiri `api::student::dto` yang **tidak** mengimpor tipe soal admin, agar kunci jawaban tidak mungkin terbawa (dicek tes `tests/api_contract/student_no_keys.rs`).

---

## 7. Galat

### 7.1 Bentuk

```rust
pub enum AppError {
    Validation { fields: Vec<FieldError> },          // 422
    NotFound { entity: &'static str },                // 404
    Forbidden { reason: DenyReason },                 // 403
    Conflict { code: ConflictCode, details: Value },  // 409
    RateLimited { code: &'static str, retry_after: u32 }, // 429
    Unauthorized { code: &'static str },              // 401
    Gone,                                             // 410
    Internal(anyhow::Error),                          // 500, detail hanya di log
}
```

Respons HTTP selalu: `{"code": "...", "message": "...", "details": {...}}`. `message` diambil dari katalog pesan berbahasa sesuai header `Accept-Language` (`id` bawaan, `en`). Galat 500 tidak pernah membawa detail internal.

### 7.2 Katalog kode galat

| Kode | HTTP | Sumber |
| --- | --- | --- |
| `validation_failed` | 422 | Umum |
| `not_found` | 404 | Umum |
| `forbidden` | 403 | Otorisasi (detail: izin atau kebijakan penentu, bila aman ditampilkan) |
| `constraint_violation` | 409 | Batasan RBAC (PRD 3.4); `details.constraint` berisi nama batasan |
| `tenant_mismatch` | 401 | §5.2 |
| `token_expired` | 401 | Access token kedaluwarsa; klien menjalankan refresh |
| `session_revoked` | 401 | Sesi dicabut (login di perangkat lain disetujui, keluarkan sesi lama) |
| `tenant_suspended` | 403 | PRD 9 |
| `invalid_credentials` | 401 | Login |
| `account_locked` | 403 | 5 kali salah password (PRD AUTH-02) |
| `account_blocked_violation` | 403 | Diblokir karena pelanggaran ujian (pesan berbeda, PRD AUTH-01) |
| `account_in_use` | 403 | PRD AUTH-03 |
| `device_approval_pending` | 403 | PRD AUTH-04 |
| `login_reset_pending` | 403 | PRD AUTH-05 |
| `login_reset_unavailable` | 403 | PRD AUTH-05 |
| `device_request_rejected` | 403 | PRD AUTH-06 |
| `token_invalid` | 422 | Token ujian salah |
| `token_rate_limited` | 429 | PRD EXM-04 |
| `exam_not_open` | 409 | Di luar jendela ujian |
| `time_over` | 409 | Simpan jawaban di luar batas (PRD EXM-10) |
| `invalid_transition` | 409 | Mesin status peserta |
| `no_time_left` | 409 | PRD PRC-06 |
| `package_locked` | 409 | PRD QB-12 |
| `duplicates` | 409 | PRD QB-09 |
| `missing_answer_key` | 422 | PRD QB-07, `details.numbers` |
| `duplicate_options` | 422 | PRD QB-07 |
| `quota_exceeded` | 429 | PRD 4.5 |
| `mfa_required` | 403 | ABAC-08 |
| `idempotency_conflict` | 409 | Kunci idempoten dipakai ulang dengan isi berbeda |
| `stale_write` | 200 (bukan galat ke pengguna) | Jawaban versi lama diabaikan; dicatat sebagai metrik |

Kode baru hanya lewat perubahan dokumen ini.

---

## 8. Autentikasi dan sesi

### 8.1 Alur login (`POST /api/v1/auth/login`)

```text
1. TenantResolver → tenant
2. RateLimiter.check(login, username)                 → account_locked
3. IdentityProvider.verify(username, password)        → invalid_credentials
     - hash argon2id → verifikasi
     - hash bcrypt (asal v1.6) → verifikasi, lalu rehash ke argon2id dalam transaksi yang sama
4. Status akun: nonaktif / diblokir pelanggaran         → account_blocked_violation
5. Bila siswa: SessionRegistry.claim(user, device)     → account_in_use / device_approval_pending /
                                                          login_reset_pending / login_reset_unavailable /
                                                          device_request_rejected
     - request_reset = true  → buat device_change_requests(kind = login_reset)
     - auto_retry   = true  → tidak membuat permintaan baru (PRD AUTH-06)
6. Buat sesi (sessions), aktifkan peran (§9.4), terbitkan access + refresh token
7. Catat login_logs; publish device_event bila relevan
```

### 8.2 Hash password

- argon2id dengan parameter dari konfigurasi; bawaan mengikuti baseline OWASP (memori 19 MiB, 2 iterasi, paralelisme 1).
- Verifikasi dijalankan di `spawn_blocking` dengan semaphore per proses agar lonjakan login (PRD 10.1: 3.000 login/60 detik) tidak menahan runtime async.
- String yang berbentuk hash bcrypt atau argon2 ditolak sebagai password (SEC-009).

### 8.3 Token

| Klaim | Isi |
| --- | --- |
| `iss` | `ezcbt` |
| `aud` | `ezcbt-api` |
| `sub` | `user_id` |
| `tid` | `tenant_id` (tidak ada untuk pengguna platform) |
| `sid` | `session_id` |
| `typ` | `access` \| `refresh` |
| `imp` | ID sesi impersonasi (hanya saat impersonasi) |

- Access token dikirim di header `Authorization`. Refresh token di cookie `HttpOnly`, `Secure`, `SameSite=Strict`, path `/api/v1/auth`.
- Refresh token dirotasi setiap dipakai; hash-nya disimpan di `sessions`. Pemakaian ulang refresh token lama mencabut sesi itu (deteksi pencurian).
- Refresh token tidak diterima di rute selain `/auth/refresh` (SEC-003).
- Pencabutan: `sessions.revoked_at` + kunci Dragonfly `t:{tid}:revoked:{sid}` (TTL = sisa umur access token). Extractor `Principal` memeriksa kunci itu.

### 8.4 Satu perangkat aktif dan izin pindah perangkat

Kunci Dragonfly:

| Kunci | Isi | TTL |
| --- | --- | --- |
| `t:{tid}:session:{uid}` | `{sid, device_id}` sesi aktif siswa | Umur refresh token; dihitung ulang setiap refresh sesi itu (ADR-0008) |
| `t:{tid}:presence:{uid}` | `device_id` | 45 detik, diperbarui heartbeat 15 detik (PRD 7.4) |

`SessionRegistry.claim` dijalankan sebagai **satu skrip Lua** agar atomik di semua node:

```text
input: uid, new_device, mode (login | approved_change | approved_reset)
if mode == login:
    cur_device = session.device bila session ada, selain itu isi presence (ADR-0008)
    if cur_device ada dan cur_device != new_device dan presence ada → return ACCOUNT_IN_USE (atau DEVICE_APPROVAL_PENDING bila peserta sedang ujian)
set session = {new_sid, new_device}
return OK (+ old_sid bila ada, untuk dicabut dan dikirimi force_logout)
```

- Status "sedang ujian" (berlangsung/diblokir) dibaca dari PostgreSQL sebelum skrip dipanggil dan diteruskan sebagai argumen.
- Refresh sesi siswa menghitung ulang TTL kunci `session` bila `sid`-nya sama (satu skrip Lua; upaya terbaik, refresh tetap berhasil bila Dragonfly gagal). Kunci yang tidak ada tidak dibuat ulang; `claim` memakai kunci `presence` sebagai gantinya (ADR-0008, Q-042).
- Persetujuan pindah perangkat / reset login: `device_change_requests` dengan `expires_at = disetujui + 15 menit` dan `used_at`; dipakai sekali (PRD AUTH-04/05). Status permintaan dibaca dari permintaan terakhir apa pun statusnya (`request_state_of`, setara `requestStateOf` v1.5.0).
- *Keluarkan sesi lama* (PRD AUTH-07): mencabut semua sesi siswa tanpa mengubah status ujian; kunci `session` dihapus, `force_logout` dikirim.

### 8.5 Rate limit

Token bucket / penghitung di Dragonfly, semua berprefix tenant:

| Kunci | Batas bawaan | Asal |
| --- | --- | --- |
| `t:{tid}:rl:login:{username}` | 5 gagal → kunci 15 menit | PRD AUTH-02 |
| `t:{tid}:rl:token:{participant}` | 5 gagal → 15 menit | PRD EXM-04 |
| `t:{tid}:rl:violation:{participant}` | Konfigurasi | PRD AC-06 |
| `t:{tid}:rl:tenant` | Per paket | PRD 4.5 (noisy neighbor) |

Bila Dragonfly tidak tersedia, rate limit login jatuh ke tabel `login_attempts` di PostgreSQL (lebih lambat tetapi tetap menegakkan).

### 8.6 Enkripsi password Kartu Login (envelope encryption)

Keputusan PRD: disimpan terenkripsi agar kartu bisa dicetak ulang.

```text
KEK (kunci induk, env EZCBT_KEK_CURRENT, versi v)
  └─ membungkus DEK per tenant  → tenants.dek_wrapped, tenants.dek_kek_version
        └─ mengenkripsi password  → students.card_password_enc (AES-256-GCM)
```

- Format `card_password_enc`: `version(1) || nonce(12) || ciphertext || tag(16)`. Nonce acak per enkripsi.
- AAD = `tenant_id || student_id || "card_password"`, sehingga ciphertext tidak dapat dipindah ke baris lain.
- Dekripsi hanya lewat use case `RevealCardPasswords` dengan izin terkunci `credentials:decrypt` (Admin Sekolah, Operator), kebijakan ABAC-04 (tidak saat impersonasi) dan ABAC-08 (MFA, Tahap C). Setiap dekripsi menulis `audit_logs` (siapa, berapa siswa, untuk kelas apa).
- Rotasi KEK: tambah `EZCBT_KEK_<baru>`, jalankan job `rewrap_deks`; DEK dan data tidak perlu dienkripsi ulang.
- DEK yang sudah dibuka di-cache di memori proses maksimal 5 menit, tidak pernah ditulis ke Dragonfly atau log.

---

## 9. Otorisasi (Symmetric RBAC + ABAC)

Rujukan: PRD bagian 3.

### 9.1 Katalog izin

Didefinisikan di kode, `crates/domain/src/authz/catalog.rs`:

```rust
pub struct PermissionDef {
    pub key: &'static str,            // "participants:force_submit"
    pub sensitivity: Sensitivity,     // Normal | Sensitive | Locked
    pub scopes: &'static [ScopeType], // cakupan yang sah
}
pub const PERMISSIONS: &[PermissionDef] = &[ /* … */ ];
```

- `ezcbt-migrator` menyinkronkan katalog ke tabel `permissions` (upsert). Menghapus izin dari katalog wajib disertai migrasi yang membersihkan `role_permissions`.
- Kunci izin memakai pola PRD 3.3 (misalnya `credentials:decrypt`, `access:manage`, `access:review`, `participants:force_submit`). Kolom *Hak* di tabel endpoint PRD 9 adalah izin kasar warisan v1.x (`exams:edit`, `analytics:grading`); katalog v2.0 memecahnya menjadi izin per aksi (misalnya `exams:edit` → `exams:update`, `participants:extend_time`, `participants:force_submit`, `devices:decide`). Pemetaan izin kasar → izin halus ditulis di tugas F0-12 dan dipakai juga oleh ETL (PRD 3.9).
- Daftar lengkap ditetapkan di tugas F0-12 sebagai tabel di `catalog.rs` dan disetujui pemilik produk; tidak ada izin di luar tabel itu.

### 9.2 Peran dan hierarki

Tabel: `roles(tenant_id, id, key, name, is_system, is_locked)`, `role_hierarchy(tenant_id, senior_id, junior_id)`, `role_closure(tenant_id, ancestor_id, descendant_id, depth)`, `role_permissions(tenant_id, role_id, permission_key)`.

- Peran sistem (PRD 3.2) di-seed per tenant saat provisioning: `admin_sekolah`, `operator`, `proktor`, `pengawas`, `koordinator_kurikulum`, `guru`, `siswa`. Peran platform (`super_admin_platform`, `support_platform`) berada di `platform_users`, bukan di `roles` tenant.
- `role_closure` dipelihara dalam transaksi yang sama dengan perubahan `role_hierarchy`; penambahan sisi yang membentuk siklus ditolak (`constraint_violation`, `details.constraint = "role_hierarchy_cycle"`).
- Izin efektif peran R = izin R ∪ izin semua `descendant` R di `role_closure`.

### 9.3 Penugasan dan cakupan

Tabel `user_role_assignments(tenant_id, id, user_id, role_id, scope_type, exam_id, session_slot_id, room_id, class_id, subject_id, valid_from, valid_until, granted_by, created_at)`.

- `scope_type ∈ {tenant, exam, exam_session, exam_room, class, subject}`; kolom referensi yang tidak relevan bernilai NULL (dicek constraint `CHECK`).
- Resolusi izin untuk sebuah aksi pada sumber daya:

```text
grants(user, permission) =
  penugasan aktif (now ∈ [valid_from, valid_until)) milik user
  ⋈ role_closure (peran yang ditugaskan → semua junior)
  ⋈ role_permissions (permission)
  → daftar (role_asal, scope)

rbac_granted = ∃ grant dengan scope yang mencakup sumber daya:
  tenant            → selalu
  exam              → resource.exam_id = scope.exam_id
  exam_session      → resource.exam_id dan session_slot_id cocok
  exam_room         → resource.exam_id dan room_id cocok
  class / subject   → resource.class_id / subject_id cocok
```

- Daftar `grant_sources` (peran asal dan cakupan) diteruskan ke Cedar sebagai konteks (§9.6).

### 9.4 Aktivasi peran dalam sesi

- Tabel `session_active_roles(tenant_id, session_id, role_id)`.
- Saat login, semua peran yang ditugaskan diaktifkan, kecuali bila kombinasi melanggar DSD; dalam kasus itu aktivasi mengikuti urutan prioritas peran (tertinggi dulu) dan respons login membawa `role_switch_required = true`.
- `PUT /api/v1/auth/session/roles` mengganti peran aktif; DSD dicek, `authz_epoch` sesi dinaikkan, kejadian dicatat di audit.

### 9.5 Batasan

Tabel `sod_constraints(tenant_id, id, kind, role_ids uuid[], max_count int, enabled bool, is_system bool)` dengan `kind ∈ {ssd, dsd}`, plus `role_cardinality(tenant_id, role_id, min_active, max_active)`.

| Batasan | Ditegakkan di | Mekanisme |
| --- | --- | --- |
| SSD | Use case `AssignRole`, import pengguna, ETL | Dalam transaksi: `SELECT … FOR UPDATE` atas penugasan user, hitung peran dalam himpunan, tolak bila ≥ `max_count` |
| DSD | Aktivasi peran (§9.4) | Dicek atas `session_active_roles` |
| Kardinalitas | `AssignRole`, `RevokeRole`, nonaktifkan/hapus user | `SELECT … FOR UPDATE` atas penugasan peran itu; tolak bila hasil < `min_active` atau > `max_active` |
| Prasyarat | `AssignRole` | Cakupan `exam_room`/`exam_session` harus merujuk ruang/sesi yang terdaftar di ujian itu; user harus staf aktif |

Batasan sistem (PRD 3.4) di-seed dengan `is_system = true` dan tidak dapat dinonaktifkan, kecuali SSD konflik kepentingan (bawaan `enabled = false`).

### 9.6 `Authorizer` dan Cedar

Port:

```rust
#[async_trait]
pub trait Authorizer {
    async fn authorize(&self, who: &Principal, action: Action, res: &Resource) -> Result<(), AppError>;
    async fn effective_permissions(&self, who: &Principal) -> Result<EffectivePermissions, AppError>;
}
```

Implementasi `CedarAuthorizer`:

1. Ambil izin efektif sesi dari cache (§9.8) atau hitung dari PostgreSQL.
2. Hitung `rbac_granted` dan `grant_sources` untuk `(action, resource)` (§9.3).
3. Bangun request Cedar: principal `User` dengan parent `Role` aktif, resource dengan atribut, dan context. Request dibangun tanpa validasi skema per request (ADR-0009): entitas dan context dibuat satu modul bertipe di `infrastructure/cedar`, dan per request hanya entitas action yang diminta (beserta grupnya, diambil sekali dari skema saat start) yang ditambahkan.
4. Evaluasi dengan PolicySet **enforce** tenant → keputusan.
5. Bila tenant punya kebijakan berstatus `shadow`: evaluasi PolicySet **shadow** (enforce + shadow); bila hasil berbeda → tulis `authz_divergences`.
6. Tulis `authz_decision_logs` untuk setiap `deny` dan setiap `allow` atas izin sensitif/terkunci.

Skema Cedar (`policies/schema.cedarschema`, ringkas):

```text
entity Role;
entity User in [Role] { impersonating: Bool };
entity Exam { owner: User, status: String };
entity Participant { exam: Exam };
entity QuestionPackage { owner: User, shared_with: Set<User> };

action "exam_runtime_writes";
action "answers:save", "exams:submit" in [Action::"exam_runtime_writes"];
// … satu action per kunci izin di catalog.rs, dihasilkan oleh xtask
```

Context per request: `rbac_granted: Bool`, `grant_scope_kinds: Set<String>`, `granted_via_admin_branch: Bool`, `granted_via_curriculum_branch: Bool`, `tenant_status: String`, `proctor_scope: String`, `assignment_window_ok: Bool`, `mfa_age_secs: Long`, `client_ip: ipaddr`, `conflict_of_interest: Bool`.

Kebijakan dasar dan bawaan (`policies/base.cedar`, `policies/abac/*.cedar`):

```cedar
@id("BASE")
permit (principal, action, resource) when { context.rbac_granted };

@id("ABAC-03")
forbid (principal, action, resource)
when { context.tenant_status == "suspended" }
unless { action in Action::"exam_runtime_writes" };

@id("ABAC-04")
forbid (principal, action in [Action::"exports:create", Action::"credentials:decrypt",
                              Action::"access:manage", Action::"data:delete"], resource)
when { principal.impersonating };

@id("ABAC-05")
forbid (principal, action in Action::"proctoring_actions", resource)
when { context.proctor_scope == "assigned_only"
       && !context.granted_via_admin_branch
       && !context.grant_scope_kinds.containsAny(["exam", "exam_session", "exam_room"]) };
```

- `granted_via_admin_branch` bernilai true bila izin berasal dari peran Operator atau Admin Sekolah (lewat pewarisan), sehingga ABAC-05 tidak membatasi keduanya.
- `granted_via_curriculum_branch` bernilai true bila izin berasal dari Koordinator Kurikulum atau peran di atasnya (lewat pewarisan), sehingga ABAC-02 tidak membatasinya (ADR-0009).
- ABAC-01 ditegakkan di Rust sebelum Cedar (tenant principal ≠ tenant sumber daya → tolak), selain oleh RLS.
- ABAC-02 (kepemilikan, dikecualikan lewat `granted_via_curriculum_branch`) dan ABAC-06/07 ditulis dengan pola yang sama; teks lengkap dibuat di tugas F0-14 dan F2-xx, divalidasi `cargo xtask check-cedar`.
- Semua kebijakan divalidasi mode `Strict` terhadap `policies/schema.cedarschema` oleh `cargo xtask check-cedar` di CI dan oleh `ezcbt-migrator`. Tes kebijakan membangun request lewat modul yang sama dengan jalur produksi, lalu memvalidasinya dengan skema (ADR-0009).
- ID kebijakan di PolicySet diambil dari anotasi `@id`, sehingga `authz_decision_logs`, `authz_divergences`, dan simulasi (§9.10) menyebut ID PRD.
- Target: p99 `authorize` (pembangunan request + evaluasi, tanpa I/O cache izin) < 1 ms (V-06, ADR-0009).
- Parameter (misalnya 30/60 menit ABAC-06, 15 menit ABAC-08) dihitung di Rust dari `tenant_settings` dan dikirim sebagai boolean konteks; Cedar tidak membaca jam.

### 9.7 Mode kebijakan

Tabel `authz_policies(tenant_id, policy_id, mode, params jsonb, version)` dengan `mode ∈ {off, shadow, enforce}`; baris tidak ada = mode bawaan dari `policies/defaults.toml`.

- PolicySet per tenant dibangun ulang saat `version` berubah dan di-cache di memori proses dengan kunci `(tenant_id, authz_epoch)`.
- Skema dan semua kebijakan di-parse dan divalidasi sekali saat proses start; PolicySet per tenant disusun dari kebijakan yang sudah di-parse, bukan dari teks (ADR-0009).
- Mode ABAC-01 s.d. 04 terkunci `enforce`.

### 9.8 Cache dan invalidasi

- Izin efektif sesi: Dragonfly `t:{tid}:authz:{sid}` berisi daftar grant + `authz_epoch` tenant saat dihitung. TTL 15 menit.
- Setiap perubahan peran, hierarki, izin peran, penugasan, batasan, kebijakan, atau `proctor_scope` menaikkan `tenants.authz_epoch` dalam transaksi yang sama, lalu (setelah commit) mem-publish `authz_changed` ke `t:{tid}:staff` dan kanal internal `t:{tid}:internal`.
- Node yang menerima `authz_changed` membuang cache lokal; koneksi WebSocket mengevaluasi ulang setiap langganan kanal dan memutus yang tidak lagi diizinkan.
- Gagal tertutup: galat evaluasi → `deny` untuk aksi staf. Dragonfly tidak tersedia → hitung langsung dari PostgreSQL.

### 9.9 Deklarasi rute

Router hanya dapat dibangun dari registri:

```rust
pub fn routes() -> RouteTable {
    RouteTable::new()
        .add(post("/admin/exams/{id}/extend-time").perm(perm::PARTICIPANTS_EXTEND_TIME).handler(extend_time))
        .add(post("/auth/login").public().handler(login))
}
```

- `perm(...)` menambahkan extractor yang menjalankan pemeriksaan RBAC kasar (`rbac_granted` tanpa atribut sumber daya). Pemeriksaan berbasis atribut dilakukan use case lewat `Authorizer` setelah sumber daya dimuat.
- `cargo xtask check-routes` memverifikasi tidak ada `Router::route` di luar registri dan setiap entri punya `perm` atau `public`.

### 9.10 Tinjauan simetris

Query di `infrastructure::postgres::authz_review`:

- **Siapa bisa X:** `role_permissions(permission = X)` → `role_closure` (naik ke semua ancestor) → `user_role_assignments` aktif → user + cakupan + peran asal; ditambah daftar kebijakan `forbid` yang dapat membatasi X.
- **Y bisa apa:** penugasan aktif Y → `role_closure` (turun) → `role_permissions`, dengan jalur pewarisan.
- **Simulasi:** memanggil `CedarAuthorizer` dengan `Principal` sintetis untuk Y dan sumber daya Z, mengembalikan keputusan, kebijakan penentu (`@id`), dan `rbac_granted`; tidak menulis decision log.

---

## 10. Akses data dan migrasi

### 10.1 Konvensi sqlx

- `sqlx::query!` / `query_as!` dengan mode offline; direktori `.sqlx/` di-commit.
- Nama migrasi: `YYYYMMDDHHMM_<urut>_<deskripsi>.sql`.
- Satu migrasi = satu perubahan logis; migrasi tidak pernah diubah setelah di-merge.

### 10.2 ID, waktu, nilai uang

- Primary key: UUIDv7 dibuat di aplikasi (`IdGenerator`). Untuk ID yang terlihat di URL publik dan tidak boleh ditebak (misalnya tiket WebSocket, token verifikasi email), pakai nilai acak 256-bit, bukan UUIDv7.
- Semua waktu `timestamptz`, disimpan UTC, ditampilkan dalam zona tenant.
- Tanggal tanpa jam (misalnya tahun ajaran) memakai `date`.

### 10.3 Expand–contract

Karena deploy bersifat rolling (dua versi berjalan bersamaan), setiap perubahan skema yang tidak kompatibel dipecah:

1. **Expand:** tambah kolom/tabel baru (nullable atau berbawaan), kode menulis ke keduanya.
2. **Migrate:** job backfill.
3. **Contract:** rilis berikutnya menghapus pemakaian lama, lalu migrasi menghapus kolom lama.

Dilarang dalam satu rilis: rename kolom, ubah tipe kolom, menambah `NOT NULL` tanpa bawaan pada tabel besar.

### 10.4 Partisi

`answers`, `exam_violations`, `exam_focus_indicators`, `audit_logs`, `login_logs`, `authz_decision_logs`, `authz_divergences` dipartisi `RANGE (created_at)` per bulan. Job `partition_maintenance` (§12) membuat partisi 3 bulan ke depan dan menjalankan retensi (PRD 10.3). Primary key tabel berpartisi menyertakan `created_at`.

Pengecualian: `answers` dipartisi berdasarkan `created_at` peserta mulai (disalin dari `exam_participants.started_at`) agar satu peserta tidak tersebar di banyak partisi.

### 10.5 Soft delete

Tabel yang dapat dihapus pengguna (siswa, soal, paket, ujian) memakai `deleted_at`. Indeks unik menyertakan `WHERE deleted_at IS NULL`. Penghapusan permanen hanya oleh job retensi atau pengakhiran tenant.

---

## 11. Realtime

Rujukan: PRD bagian 7.

### 11.1 Koneksi

1. `POST /api/v1/ws/ticket` (butuh access token) → tiket acak 256-bit, disimpan `t:{tid}:wsticket:{ticket}` = `{uid, sid}`, TTL 30 detik, sekali pakai (`GETDEL`).
2. `GET /ws?ticket=…` di host tenant → upgrade. Query string tidak dicatat di log (filter di `tower-http::trace`).
3. Koneksi terikat `ConnCtx { tenant_id, user_id, session_id, active_roles, authz_epoch }`.

### 11.2 Struktur per node

```text
Dragonfly SUBSCRIBE (1 klien subscriber per node)
        │
   TopicRouter  ── HashMap<Topic, Vec<ConnId>> (refcount)
        │
   per koneksi: mpsc bounded (WS_OUTBOUND_QUEUE) → task writer → socket
```

- Node hanya `SUBSCRIBE` ke kanal yang punya penerima lokal; `UNSUBSCRIBE` saat refcount 0.
- Antrean keluar penuh → koneksi ditutup kode **4008**; klien menyambung ulang dan mengambil snapshot.

### 11.3 Kanal dan izin langganan

| Kanal | Diikuti otomatis | Syarat langganan |
| --- | --- | --- |
| `t:{tid}:user:{uid}` | ya, oleh user itu | — |
| `t:{tid}:staff` | ya, oleh staf | Peran staf aktif |
| `t:{tid}:exam:{eid}:staff` | lewat frame `subscribe` | `Authorizer`: `exams:monitor` pada ujian itu (termasuk ABAC-05/06) |
| `t:{tid}:exam:{eid}:students` | ya, saat peserta memulai ujian | Peserta terdaftar |
| `platform:broadcast` | ya, oleh staf | — |

### 11.4 Amplop event

```json
{ "type": "violation", "tenant_id": "…", "topic": "exam:…:staff", "seq": 1842, "at": "2026-12-01T08:15:02.120Z", "data": { } }
```

- `seq` = `INCR t:{tid}:seq:{topic}`, dibuat oleh pengirim sebelum `PUBLISH`.
- Nama event dan bentuk `data` mengikuti katalog PRD 7.3; skema JSON tiap event ada di `crates/api/src/ws/events.rs` dan diekspor ke frontend (`events.schema.json`).

### 11.5 Penggabungan progres

- `participant_progress` per peserta digabung di node pengirim: maksimal 1 per 2 detik.
- Node staf menggabungkan progres yang diterima menjadi `progress_batch` tiap 1 detik per koneksi.

### 11.6 Tulis dulu, siarkan kemudian

`TenantTx::emit(event)` menampung event; `commit()` hanya mem-publish setelah commit berhasil. Bila publish gagal, event dibuang dan dicatat (klien akan menutup celah lewat `seq` + snapshot REST). Tidak ada outbox persisten di v2.0; bila hasil uji pilot menunjukkan perlu, ADR.

### 11.7 Presence

Frame `ping` klien tiap 15 detik → `SET t:{tid}:presence:{uid} {device} EX 45`. Status *Sudah Masuk/Login* = presence ada dan peserta berstatus `terjadwal`. Perubahan presence tidak disiarkan per heartbeat; Live Monitoring menerima `participant_status` hanya saat status turunan berubah (dideteksi job ringan per ujian aktif tiap 10 detik).

---

## 12. Job latar

Tabel `jobs(id, tenant_id NULL, kind, payload jsonb, dedupe_key UNIQUE NULL, run_at, status, attempts, max_attempts, locked_by, locked_until, last_error, created_at)` dan `job_schedules(kind, tenant_id NULL, cron, next_run_at, enabled)`.

- Worker mengambil job: `SELECT … WHERE status = 'queued' AND run_at <= now() ORDER BY run_at FOR UPDATE SKIP LOCKED LIMIT $n` (role `ezcbt_worker`), lalu menjalankan pekerjaannya dengan `TenantTx` untuk tenant job tersebut.
- Retry backoff eksponensial; setelah `max_attempts` → `failed` + alert.
- Penjadwal berulang membuat job dengan `dedupe_key` (misalnya `auto_submit:{tid}:{yyyyMMddHHmm}`) sehingga beberapa worker tidak membuat duplikat.

| Job | Jadwal | Rujukan PRD |
| --- | --- | --- |
| `auto_submit_expired` | Tiap menit, per tenant dengan setelan aktif | PRC-10 |
| `presence_status_sweep` | Tiap 10 detik, per ujian aktif | PRC-01 |
| `ai_grade_answers` | On-demand | RES-04 |
| `import_students`, `import_questions`, `import_photos_zip` | On-demand | MST-02/03, QB-09/13 |
| `export_results`, `export_tenant_data` | On-demand | RES-07, PLT-05 |
| `recalculate_scores` | On-demand | RES-05 |
| `partition_maintenance` | Harian | §10.4 |
| `retention_purge` | Harian | PRD 10.3 |
| `tenant_usage_daily` | Harian 00:15 zona tenant | PRD 4.5 |
| `rewrap_deks` | On-demand | §8.6 |
| `assignment_expiry` | Tiap 5 menit | PRD 3.3 (menaikkan `authz_epoch` bila ada penugasan kedaluwarsa) |

`auto_submit_expired` memakai fungsi waktu yang sama dengan halaman ujian (§13.2), mengumpulkan peserta yang lewat tenggat > 2 menit, menulis `exam_force_submits(actor_type = 'system', reason = 'time_over')`, dan mengirim satu `system_notice` per ujian.

---

## 13. Mesin ujian

### 13.1 Paper peserta

- Saat peserta memulai (`POST /student/exams/{id}/start` dengan token benar), dibuat `participant_question_orders`: urutan soal, urutan opsi per soal, dan seed acak pasangan kanan menjodohkan, memakai CSPRNG. Urutan ini tetap untuk seluruh perangkat (PRD STU-04).
- `GET /student/exams/{id}/paper` membangun DTO dari urutan tersimpan, tanpa `is_correct` dan tanpa kunci pasangan; versi jawaban terakhir per soal disertakan agar klien melanjutkan penghitung versinya.

### 13.2 Waktu

Modul murni `domain::exam_time`:

```text
input : exam.duration, session_window[start, end], participant.started_at,
        late_cut_enabled, extensions[], tenant.answer_tolerance (bawaan 5 menit)
durasi_efektif = exam.duration
                 − (late_cut_enabled ? max(0, started_at − session.start) : 0)
                 + Σ extensions
tenggat_peserta = started_at + durasi_efektif
batas_simpan    = min(tenggat_peserta, batas_jendela) + answer_tolerance
batas_submit    = batas_jendela + 15 menit                        (PRD EXM-10)
auto_submit     = now > tenggat_peserta + 2 menit                 (PRD PRC-10)
```

`batas_jendela` = `session.end`, atau `session.end + Σ extensions` **[Q-001]**: PRD belum menetapkan apakah tambahan waktu juga memperpanjang batas jendela sesi. Sampai dijawab, perilaku v1.6 dipertahankan (diporting dari `getEffectiveExamWindow` dan dibuktikan dengan tes paritas).

Diuji dengan `proptest`: durasi efektif tidak pernah negatif; menambah extension tidak pernah memajukan tenggat; hasil identik untuk zona WIB, WITA, WIT.

### 13.3 Simpan jawaban

```sql
-- dalam TenantTx, setelah SELECT … FOR SHARE pada baris exam_participants (status = 'berlangsung')
INSERT INTO answers (tenant_id, participant_id, question_id, value, version, started_at_partition, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, now())
ON CONFLICT (tenant_id, participant_id, question_id, started_at_partition)
DO UPDATE SET value = EXCLUDED.value, version = EXCLUDED.version, updated_at = now()
WHERE answers.version < EXCLUDED.version
RETURNING version;
```

- Tidak ada baris yang dikembalikan → `stale_write` (respons 200 dengan `applied: false`).
- Submit mengunci `exam_participants` dengan `FOR UPDATE`, sehingga simpan jawaban yang datang bersamaan menunggu dan kemudian melihat status `selesai` → ditolak `invalid_transition`. Ini menutup *race condition* v0.4.7.
- `POST …/answers/sync` menerima maksimal 200 jawaban per request dan memprosesnya dalam satu transaksi.

### 13.4 Penilaian

- Fungsi murni per tipe soal di `domain::scoring`. Aturan skor PG Kompleks, B/S Majemuk, dan Menjodohkan **diporting apa adanya dari v1.6** dan didokumentasikan dalam ADR-0006 saat porting (bagian dari tugas F1); tidak ada aturan baru.
- Kegagalan memuat data saat penilaian → galat dan job/request diulang, tidak pernah menyimpan nilai 0 (SEC/LOGIC-008).
- Hitung Ulang Nilai (RES-05) memakai fungsi yang sama dan tidak menyentuh `essay_grades`.

### 13.5 Status peserta

`domain::participant::transition(from, event) -> Result<to, DomainError>` mengikuti diagram PRD 6.5 (EXM-11). Setiap transisi menulis jejak (`participant_status_history`) dengan pelaku (user, sistem).

### 13.6 Anti-cheat di server

- `POST /student/exams/{id}/violations` membawa `client_event_id` (idempoten). Strike dihitung dari pelanggaran sejak `strike_reset_at`. Mencapai batas tenant → status `diblokir` dalam transaksi yang sama, event `violation` + `participant_status`.
- Indikasi fokus (`/indicators`) tidak dihitung sebagai strike; maks. 100 per peserta (PRD AC-04).

---

## 14. Penyimpanan file

- Port `ObjectStorage { put_stream, get_stream, delete, head }`; implementasi S3-compatible swakelola (pilihan produk di **[ADR-S04]**).
- Kunci objek: `tenants/{tenant_id}/{kategori}/{uuid}.{ext}`; kategori: `media`, `photos`, `exports`, `imports`, `signatures`.
- Upload lewat backend (streaming multipart): `infer` memeriksa magic bytes dari chunk pertama; SVG, HTML, XML, dan skrip ditolak (SEC-006). Batas ukuran: media 100 MB, foto per file sesuai konfigurasi, ZIP foto dengan batas rasio dekompresi (perlindungan zip bomb).
- Unduh lewat `GET /api/v1/media/{media_id}?exp=…&sig=…`: URL bertanda tangan HMAC-SHA256 (`MEDIA_URL_SECRET`) atas `tenant_id`, `media_id`, dan `exp`, sehingga bisa dipakai langsung oleh `<img>`, `<audio>`, `<video>` (termasuk range request) tanpa header `Authorization`. Server memeriksa tanda tangan, kedaluwarsa, dan bahwa host request = tenant pemilik media.
- Masa berlaku URL: untuk paper siswa = tenggat peserta + 60 menit; untuk staf 60 menit. URL diterbitkan di DTO yang memuat konten (paper, detail soal, wacana).
- Respons media membawa `Content-Security-Policy: sandbox`, `X-Content-Type-Options: nosniff`, `Cache-Control: private, max-age=<sisa exp>`. Tidak ada URL publik ke bucket.
- Konten soal menyimpan rujukan `media_id`, bukan URL mentah; ETL menulis ulang tautan `/uploads/…` dan `/api/uploads/…` dari v1.6 (PRD 12).

---

## 15. AI (koreksi esai)

- Port `AiGrader { suggest(input: GradeInput) -> GradeSuggestion }`; adapter Gemini, OpenAI, Anthropic memakai `reqwest`.
- Sumber kunci (PRD 4.5): kunci milik sekolah (terenkripsi dengan DEK tenant) bila aktif, selain itu kunci platform dengan kuota. Bila kunci sekolah gagal, job gagal dengan pesan jelas; **tidak** beralih diam-diam ke kuota platform.
- Data yang dikirim ke penyedia: teks soal, rubrik/pembahasan, bobot, dan teks jawaban. Nama, NISN, dan identitas siswa lain **tidak** dikirim.
- Kuota dihitung per jawaban yang dinilai, dicatat di `tenant_usage_daily` dan penghitung Dragonfly harian.
- Hasil disimpan sebagai saran (`ai_grading_suggestions`); nilai final tetap ditulis guru ke `essay_grades`.

---

## 16. Observability

- Setiap span membawa `tenant_id`, `user_id` (bila ada), `request_id`, `route`. Body request/respons tidak dicatat.
- Redaksi wajib di formatter log: field bernama `password`, `token`, `secret`, `authorization`, `cookie`, `card_password`, `api_key`, `value` (isi jawaban).
- Metrik minimum:

| Metrik | Jenis | Label |
| --- | --- | --- |
| `http_request_duration_seconds` | histogram | route, status, tenant |
| `answer_save_duration_seconds` | histogram | tenant |
| `answer_stale_writes_total` | counter | tenant |
| `ws_connections` | gauge | tenant, kind (student/staff) |
| `ws_event_latency_seconds` | histogram | type |
| `ws_queue_overflow_total` | counter | tenant |
| `authz_decisions_total` | counter | decision, policy_id |
| `authz_divergences_total` | counter | policy_id, tenant |
| `authz_eval_duration_seconds` | histogram | |
| `jobs_lag_seconds` | gauge | kind |
| `db_pool_in_use` | gauge | role |

- Alert (PRD 10.6): galat simpan jawaban, `jobs_lag_seconds` > 120 saat ada ujian aktif, replikasi tertinggal, Dragonfly tidak tersedia, `authz_divergences_total` naik saat mode shadow.

---

## 17. Pemetaan keamanan dari audit v1.1.1

| Temuan v1.x | Penegakan v2.0 |
| --- | --- |
| SEC-001 kunci jawaban ke siswa | DTO siswa terpisah (§6.4) + tes kontrak |
| SEC-002 password admin bawaan | Admin pertama dari wizard/`DEFAULT_ADMIN_PASSWORD` sekali pakai, tidak ada reset saat startup |
| SEC-003 secret JWT | §4, §8.3 |
| SEC-004 password teks siswa | Enkripsi §8.6 + izin terkunci `credentials:decrypt` |
| SEC-005 hak akses hanya di menu | §9, `check-routes` |
| SEC-006 upload berbahaya | §14 |
| SEC-009 hash sebagai password | §8.2 |
| SEC-010 port DB/Redis terbuka | §19.3 jaringan privat |
| SEC-011 token ujian | Halaman konfirmasi tidak menerima token; daftar ujian mengikuti `hide_token` |
| LOGIC-003 durasi di server | §13.2 |
| LOGIC-004 nilai esai | Validasi terhadap bobot soal |
| LOGIC-005 transisi status | §13.5 |
| LOGIC-006 jendela sesi | `exam_time` tunggal, zona tenant |
| LOGIC-007 soal terkunci | `package_locked` |
| LOGIC-008 nilai 0 saat galat | §13.4 |
| CODE-002 hub WebSocket panic | Antrean terbatas per koneksi, task terisolasi, kode tutup 4008 |

---

## 18. Strategi pengujian

| Suite | Lokasi | Isi |
| --- | --- | --- |
| Unit domain | `crates/domain` | Waktu, penilaian, status, validasi soal; `proptest` |
| Repository | `crates/infrastructure/tests` | PostgreSQL nyata (testcontainers), migrasi penuh dijalankan |
| Isolasi | `tests/isolation` | §5.8 |
| Otorisasi | `tests/authz` | Matriks peran × rute dari PRD 3.2; batasan §9.5; kebijakan ABAC per mode |
| Kontrak API | `tests/api_contract` | Respons divalidasi ke `openapi.json`; DTO siswa tanpa kunci |
| Paritas | `tests/parity` | Satu tes per entri *Fixed* CHANGELOG v1.x yang relevan |
| Realtime | `tests/realtime` | 2–3 node `ezcbt-api` + Dragonfly dalam satu tes; urutan `seq`, overflow 4008 |
| Beban | `load/k6` | Skenario Gerbang 1 (PRD 10.1) |

---

## 19. Deployment (server sendiri)

### 19.1 Topologi minimum

```text
Internet (2 ISP) ── reverse proxy (TLS, ACME, domain tenant) ── host app A ── ezcbt-api, ezcbt-worker, PgBouncer
                                                              └ host app B ── ezcbt-api, ezcbt-worker, PgBouncer
host data 1: PostgreSQL primary, Dragonfly primary, object storage node
host data 2: PostgreSQL standby (streaming replication), Dragonfly replica, object storage node
lokasi kedua: salinan backup terenkripsi (PRD 10.4)
```

Host boleh berupa VM di atas hypervisor (misalnya Proxmox) selama host app A/B dan host data 1/2 berada di **mesin fisik berbeda**.

### 19.2 Komponen yang dipilih lewat spike/ADR

| Komponen | Kandidat | ADR |
| --- | --- | --- |
| Reverse proxy dengan TLS on-demand untuk domain kustom | HyperNGX (Nginx Proxy Manager internal), Caddy | ADR-S06 |
| Object storage | MinIO, Garage, SeaweedFS | ADR-S04 |
| Failover PostgreSQL | Manual terdokumentasi atau Patroni | ADR-S07 |
| Backup PostgreSQL (PITR) | pgBackRest atau WAL-G | ADR-S07 |

### 19.3 Jaringan dan rahasia

- PostgreSQL, PgBouncer, Dragonfly, dan object storage hanya mendengarkan di jaringan privat antar-host; tidak ada port yang terbuka ke internet selain reverse proxy (80/443).
- Rahasia (`JWT_*`, `EZCBT_KEK_*`, kredensial DB/S3) disimpan di file env dengan izin `0600` milik user layanan, tidak di repositori, tidak di image container.

### 19.4 Proses deploy

1. CI membangun image/binary bertanda versi + SBOM.
2. `ezcbt-migrator` dijalankan (migrasi *expand*, sinkronisasi katalog izin, validasi kebijakan Cedar).
3. Rolling restart `ezcbt-api` per host: node mengirim `reconnect_hint`, berhenti menerima koneksi baru, menunggu koneksi berkurang (maks. 60 detik), lalu berhenti.
4. Restart `ezcbt-worker`.
5. Frontend: aset baru diunggah; Service Worker mendeteksi versi baru (ARCHITECTURE-FRONTEND.md §12).

Deploy diblokir otomatis bila ada ujian berstatus berlangsung di tenant mana pun dengan peserta > 0, kecuali dipaksa oleh Super Admin dengan alasan tercatat.

---

## 20. Hal yang wajib diverifikasi sebelum dipakai

| ID | Yang diverifikasi | Spike |
| --- | --- | --- |
| V-01 | `set_config(…, true)` + sqlx + PgBouncer transaction mode: tidak ada kebocoran konteks antar-transaksi di bawah beban | S-01 |
| V-02 | `fred` dengan Dragonfly: pub/sub, `INCR`, skrip Lua `SessionRegistry.claim`, reconnect | S-02 |
| V-03 | Latensi event 3 node + Dragonfly dengan 5.000 koneksi | S-02 |
| V-04 | p95 simpan jawaban < 150 ms pada perangkat keras produksi | S-03 |
| V-05 | Pilihan object storage dan klien Rust-nya | S-04 |
| V-06 | Evaluasi Cedar p99 < 1 ms dengan PolicySet bawaan | S-05 |
| V-07 | TLS on-demand domain kustom di reverse proxy | S-06 |

---

## 21. Riwayat dokumen

| Versi | Tanggal | Perubahan |
| --- | --- | --- |
| 1.0 | 30 Nov 2026 | Versi awal |
| 1.1 | 5 Des 2026 | §8.4: TTL kunci `session` diperpanjang saat refresh; `claim` memakai `presence` bila kunci `session` tidak ada (ADR-0008, Q-042) |
| 1.2 | 5 Des 2026 | §3, §9.6, §9.7: versi `cedar-policy`, cara membangun request Cedar, context `granted_via_curriculum_branch`, validasi dan pemuatan kebijakan (ADR-0009) |
