# PRD — Ezyverse CBT Multi-Tenant (Rust Edition)

Nov 28, 2026 · @Andi Lala

## 1. Ringkasan eksekutif

Ezyverse CBT v2.0 (sebelumnya EXAM CBT EDU / GoCBT) adalah penulisan ulang GoCBT v1.6 menjadi satu platform SaaS multi-tenant: satu deployment melayani banyak sekolah, dengan seluruh fitur v1.6 dipertahankan dan backend dipindah dari Go ke Rust (Axum). Target utamanya adalah paritas fitur 100% dengan v1.6, isolasi data antar-sekolah yang terbukti lewat pengujian, dan rilis tanpa langkah SQL manual per sekolah.

**Kondisi saat ini (v1.6.0, 27 Nov 2026).** Dalam enam bulan (v0.1.0 pada 2 Jun 2026 sampai v1.6.0), produk ini sudah matang: bank soal dengan 6 tipe soal dan import/export Word, ujian dengan anti-cheat dan penguncian perangkat, Live Monitoring dengan aksi massal, laporan pelanggaran, koreksi esai berbantuan AI, serta administrasi cetak (Kartu Login, Daftar Hadir, Berita Acara).

**Masalah yang diselesaikan v2.0.** Changelog v1.x menunjukkan biaya operasional yang tumbuh seiring jumlah sekolah:

- **Satu instance dan satu database per sekolah.** Empat dari tujuh rilis terakhir (v1.3.0, v1.4.0, v1.5.0, v1.6.0) mewajibkan file `update_production_*.sql` dijalankan "pada setiap database aplikasi". Salah user saat menjalankannya pernah membuat login gagal dengan pesan "Username tidak ditemukan" (v1.2.0).
- **Deployment tidak dirancang untuk banyak instance.** `deploy-vps.sh` menimpa konfigurasi Nginx dan hanya aman untuk satu aplikasi per server (v1.1.1).
- **Nilai yang di-hardcode untuk satu sekolah.** Zona waktu WIB tertanam di `getEffectiveExamWindow`, tahun ajaran bawaan `2026/2027`, dan pengelompokan kelas X/XI/XII khusus SMA.
- **Pembaruan frontend bergantung pada pengguna.** Hampir setiap rilis meminta pengguna menekan Ctrl+Shift+R agar Service Worker memakai versi baru.

**Lingkup v2.0.** Semua kapabilitas v1.6 (bagian 6), ditambah lapisan platform: manajemen tenant, domain per sekolah, paket langganan dan kuota, konsol operator platform, serta alat migrasi dari database v1.x.

## 2. Tujuan, non-tujuan, dan metrik keberhasilan

v2.0 berhasil bila satu cluster melayani banyak sekolah sekaligus tanpa satu pun kebocoran data antar-tenant, dan setiap sekolah merasakan perilaku ujian yang identik dengan v1.6.

**Tujuan**

1. **G1 Paritas fitur.** Semua kapabilitas v1.6 tersedia di v2.0, diverifikasi lewat checklist paritas (bagian 6).
2. **G2 Isolasi tenant.** Data, file, sesi, kanal realtime, dan kuota setiap sekolah terpisah secara teknis, bukan hanya lewat filter di kode aplikasi.
3. **G3 Operasional satu-klik.** Sekolah baru aktif lewat wizard; rilis baru menjalankan migrasi database otomatis untuk semua tenant.
4. **G4 Skala serentak.** Platform menahan puncak ujian serentak beberapa sekolah (misalnya PAS/PAT di minggu yang sama) dengan latensi stabil.
5. **G5 Kepatuhan.** Data siswa (sebagian besar anak di bawah umur) dikelola sesuai UU PDP, dengan sekolah sebagai pengendali dan platform sebagai prosesor.

**Non-tujuan v2.0**

- LMS, materi ajar, atau tugas harian.
- Modul SIM Sekolah lain (PPDB, keuangan, rapor). Integrasi data master hanya disiapkan lewat API.
- Proctoring berbasis kamera/mikrofon atau AI pengenal wajah.
- Aplikasi native Android/iOS. Siswa tetap memakai PWA dan Safe Exam Browser/Exambro.
- Marketplace bank soal antar-sekolah (kandidat v2.x).

**Metrik keberhasilan (target usulan, divalidasi saat uji beban)**

| Metrik | Target | Cara ukur |
| --- | --- | --- |
| Kebocoran data antar-tenant | 0 temuan | Suite uji isolasi RLS di CI + pentest sebelum GA |
| Peserta ujian serentak per cluster | ≥ 10.000 | Uji beban k6 dengan pola simpan jawaban nyata |
| Latensi simpan jawaban (p95) | < 150 ms | Metrik server `answer_save_duration` |
| Latensi event realtime ke pengawas (p95) | < 1 detik | Selisih waktu event dibuat dan diterima di klien staf |
| Jawaban hilang | 0 | Rekonsiliasi antrean IndexedDB dengan tabel jawaban |
| Waktu onboarding sekolah baru | < 30 menit | Dari pendaftaran sampai siswa bisa login |
| Langkah SQL manual per rilis | 0 | Migrasi otomatis di pipeline deploy |
| Ketersediaan saat jendela ujian | 99,9% | Uptime terukur hanya pada jam ujian terjadwal |
| Paritas fitur v1.6 | 100% | Checklist bagian 6 lulus UAT pilot |

## 3. Persona dan kontrol akses

Ezyverse CBT memakai **Symmetric RBAC** (level 4 model RBAC NIST) sebagai fondasi, ditambah lapisan **ABAC kontekstual** yang dinyalakan bertahap: peran menentukan *apa* yang boleh dilakukan, atribut konteks (penugasan, waktu, kepemilikan, status tenant) menentukan *kapan dan terhadap data mana*. Keputusan akhir: diizinkan hanya bila RBAC memberi izin dan tidak ada kebijakan yang melarang.

### 3.1 Model

Model RBAC NIST terdiri dari empat level kumulatif: flat, hierarchical, constrained, dan symmetric; setiap level menambah tepat satu syarat ([NIST, Sandhu–Ferraiolo–Kuhn 2000](https://www.nist.gov/publications/nist-model-role-based-access-control-towards-unified-standard)). Level symmetric sudah mencakup hierarki dan batasan, yaitu isi RBAC3 pada model RBAC96, ditambah tinjauan izin–peran.

| Level NIST | Syarat yang ditambahkan | Wujud di Ezyverse CBT |
| --- | --- | --- |
| 1. Flat | User–peran dan izin–peran many-to-many; user memakai izin beberapa peran sekaligus | Satu akun boleh memegang Guru dan Pengawas sekaligus |
| 2. Hierarchical | Hierarki peran (partial order) dengan pewarisan izin | Graf pewarisan peran (3.2), misalnya Proktor mewarisi Pengawas |
| 3. Constrained | Pemisahan tugas statis dan dinamis | SSD, DSD, kardinalitas, prasyarat (3.4) |
| 4. Symmetric | Tinjauan izin–peran setara tinjauan user–peran | "Siapa bisa X?" dan "Y bisa apa?" beserta asal izinnya (3.7) |
| + ABAC kontekstual | Di luar model NIST | Kebijakan atribut: penugasan, waktu, kepemilikan, status tenant, impersonasi (3.5) |

**Prinsip**

- **Default tolak.** Tanpa izin eksplisit, akses ditolak.
- **Larangan menang.** Kebijakan `forbid` selalu mengalahkan izin dari peran mana pun.
- **Otorisasi bukan validasi.** Kebijakan menjawab *siapa boleh*; aturan bisnis (paket terkunci, transisi status, jendela ujian) tetap di lapisan domain dan berlaku untuk semua peran.
- **RLS tetap pagar terakhir.** Kesalahan kebijakan tidak pernah membuka data tenant lain.
- **Menu bukan keamanan.** Frontend menerima daftar izin efektif hanya untuk menampilkan menu; setiap keputusan dibuat di server.

### 3.2 Peran dan hierarki

Peran tenant membentuk dua cabang, pengawasan dan kurikulum, yang bertemu di Operator dengan Admin Sekolah di puncak; Siswa dan peran platform berdiri sendiri dan dipisah batasan SSD.

&#91;embedded content: hierarki peran · 6 peran tenant, 2 peran platform, Siswa\]

| Peran | Mewarisi | Izin tambahan utama | Cakupan bawaan |
| --- | --- | --- | --- |
| Pengawas | – | Live Monitoring, peringatkan, tambah waktu, Daftar Hadir, isi Berita Acara, Laporan Pelanggaran ujiannya | Penugasan; seluruh tenant bila `proctor_scope = all_exams` |
| Proktor | Pengawas | Keputusan perangkat dan reset login, keluarkan sesi lama, buka blokir, buka kembali, paksa kumpul | Sama dengan Pengawas |
| Guru | – | Bank soal, ujian, koreksi esai, dan hasil miliknya | Kepemilikan (ABAC-02) |
| Koordinator Kurikulum (baru) | Guru | Semua bank soal, ujian, dan hasil; hitung ulang nilai; semua Laporan Pelanggaran | Tenant |
| Operator | Proktor, Koordinator Kurikulum | Data master, Kartu Login dan password siswa, daftar pengguna (lihat) | Tenant |
| Admin Sekolah | Operator | Pengaturan sekolah dan keamanan, pengguna, kontrol akses, audit | Tenant |
| Siswa | – | Ujian dan profil sendiri | Diri sendiri |
| Super Admin Platform | Support Platform | Tenant, paket, kuota, kebijakan platform | Platform |
| Support Platform | – | Lihat data tenant lewat impersonasi berizin (alasan wajib, maks. 60 menit, tercatat) | Satu tenant per sesi |

Peran kustom (P1) dibuat Admin Sekolah dari katalog izin dan boleh mewarisi peran sistem, tetapi tidak boleh memuat izin terkunci. Kepala Sekolah tetap berupa data untuk dokumen cetak; bila perlu melihat hasil, ia diberi peran Auditor (P1).

### 3.3 Izin, cakupan, penugasan, dan aktivasi peran

Setiap penugasan peran membawa cakupan dan masa berlaku, sehingga "Pengawas Ruang 3 pada PAS Matematika hari Senin" adalah satu baris data, bukan peran baru.

- **Katalog izin** ditetapkan kode dengan pola `modul:aksi` (misalnya `exams:edit`, `participants:force_submit`, `credentials:decrypt`, `access:manage`). Setiap izin punya tingkat sensitivitas (*normal*, *sensitif*, *terkunci*) dan daftar cakupan yang sah. Izin terkunci hanya dapat dimiliki peran sistem yang ditentukan platform.
- **Penugasan** = (user, peran, cakupan, `valid_from`, `valid_until`, pemberi). Cakupan: `tenant`, `exam`, `exam_session` (ujian + sesi), `exam_room` (ujian + ruang), `class`, `subject`.
- **Cakupan ikut diwariskan.** Proktor yang ditugaskan untuk Ruang 3 mewarisi izin Pengawas *hanya* untuk Ruang 3.
- **Masa berlaku** opsional; penugasan kedaluwarsa otomatis berhenti berlaku tanpa perlu dicabut manual.
- **Aktivasi peran per sesi.** Saat login, semua peran yang tidak bentrok DSD langsung aktif. Bila ada bentrokan, user memilih peran aktif lewat pengalih *Bertindak sebagai* di header; daftar peran aktif tersimpan di sesi dan tercatat di audit.
- **Pengaturan tenant `proctor_scope`:** `all_exams` (bawaan, Pengawas dan Proktor bercakupan seluruh ujian sekolah seperti v1.6) atau `assigned_only` (hanya ujian/ruang/sesi yang ditugaskan). Pengawas dari luar sekolah cukup diberi peran Pengawas tanpa peran Guru, sehingga tidak dapat melihat bank soal.

| Sensitivitas | Contoh izin | Perlakuan |
| --- | --- | --- |
| Normal | `exams:view`, `participants:warn` | Dapat diberikan ke peran apa pun, termasuk peran kustom |
| Sensitif | `participants:force_submit`, `exports:create`, `results:recalculate` | Setiap pemakaian tercatat di audit dengan pelaku dan cakupannya |
| Terkunci | `credentials:decrypt`, `access:manage`, `settings:security` | Hanya peran sistem tertentu; tidak dapat dimasukkan ke peran kustom; ditolak saat impersonasi |

### 3.4 Batasan (constrained RBAC)

Batasan statis diperiksa saat penugasan dibuat, batasan dinamis saat peran diaktifkan dalam sesi; keduanya dijalankan di server dan dicatat bila menolak.

| Jenis | Aturan bawaan | Dapat diubah tenant |
| --- | --- | --- |
| SSD | Siswa tidak dapat memegang peran staf apa pun | Tidak |
| SSD | Peran platform tidak dapat memegang peran tenant; akses ke tenant hanya lewat impersonasi | Tidak |
| SSD (opsional) | Pembuat paket soal suatu ujian tidak dapat ditugaskan sebagai Pengawas ujian itu | Ya, bawaan mati |
| DSD | Auditor (peran baca-saja, P1) tidak dapat aktif bersamaan dengan Operator atau Admin Sekolah dalam satu sesi, agar tinjauan tidak tercampur perubahan data | Tidak |
| DSD | Sesi impersonasi hanya mengaktifkan peran *Support*, tidak pernah peran Admin Sekolah tenant | Tidak |
| Kardinalitas | Minimal 1 Admin Sekolah aktif per tenant (aturan v1.2.1); minimal 2 Super Admin Platform | Batas atas jumlah Admin dapat diatur |
| Prasyarat | Penugasan bercakupan `exam_room` / `exam_session` hanya untuk ruang atau sesi yang memang dipakai ujian itu, dan hanya untuk akun staf aktif | Tidak |

**Penegakan**

- SSD dan kardinalitas dicek dalam transaksi yang mengunci baris penugasan user dan peran terkait, sehingga dua admin yang menugaskan bersamaan tidak dapat melanggar batasan.
- Pelanggaran ditolak dengan kode `constraint_violation` dan nama batasannya, misalnya "Siswa tidak dapat memegang peran staf".
- Batasan juga dicek ulang saat import pengguna massal dan saat ETL migrasi.

### 3.5 Lapisan ABAC kontekstual

ABAC dipakai untuk mempersempit izin yang sudah diberikan peran, bukan untuk memberi izin baru; dengan begitu matriks peran tetap menjadi jawaban utama "siapa bisa apa", dan tinjauan simetris tetap bermakna.

**Atribut yang tersedia untuk kebijakan**

| Kategori | Atribut |
| --- | --- |
| Subjek | Peran aktif dan cakupannya, status akun, waktu verifikasi MFA terakhir, sedang diimpersonasi atau tidak, perangkat |
| Sumber daya | `tenant_id`, pemilik (`created_by`), dibagikan kepada, status ujian, jendela sesi, ruang/sesi/kelas peserta, sensitivitas data |
| Lingkungan | Waktu server dalam zona tenant, status tenant, mode pemeliharaan, alamat IP, kanal (REST atau WebSocket) |

**Kebijakan bawaan**

| ID | Kebijakan | Efek | Tahap |
| --- | --- | --- | --- |
| ABAC-01 | Tenant subjek harus sama dengan tenant sumber daya (lapis tambahan di atas RLS) | Larang | A |
| ABAC-02 | Guru hanya mengubah paket soal, ujian, dan hasil miliknya atau yang dibagikan kepadanya | Izin bersyarat | A |
| ABAC-03 | Tenant ditangguhkan: semua penulisan ditolak, kecuali simpan jawaban dan submit ujian yang sedang berjalan | Larang | A |
| ABAC-04 | Saat impersonasi: ekspor data, buka password Kartu Login, ubah kontrol akses, dan hapus data ditolak | Larang | A |
| ABAC-05 | Bila `proctor_scope = assigned_only`, aksi pengawasan hanya pada peserta di ujian/ruang/sesi yang ditugaskan | Izin bersyarat | B |
| ABAC-06 | Penugasan Pengawas/Proktor bercakupan ujian aktif mulai 30 menit sebelum sampai 60 menit setelah jendela sesinya | Izin bersyarat | B |
| ABAC-07 | Konflik kepentingan (opsional): pembuat paket tidak dapat mengawasi ujiannya | Larang | B |
| ABAC-08 | Buka password Kartu Login dan ubah kontrol akses mensyaratkan verifikasi MFA ≤ 15 menit terakhir | Larang bila tidak | C |
| ABAC-09 | Aksi terkunci hanya dari rentang IP jaringan sekolah (opsional per tenant) | Larang | C |
| ABAC-10 | Perubahan izin terkunci butuh persetujuan Admin Sekolah kedua bila tenant punya ≥ 2 admin | Larang sampai disetujui | D |

Angka waktu di ABAC-06 dan ABAC-08 adalah usulan dan menjadi parameter kebijakan yang dapat diatur per tenant. Siswa memakai kebijakan tersendiri yang sederhana: hanya peserta miliknya sendiri, di ujian tempat ia terdaftar.

### 3.6 Alur keputusan otorisasi

Setiap request melewati satu titik penegakan (extractor Axum) yang memanggil satu titik keputusan: RBAC dicek lebih dulu karena murah, lalu kebijakan ABAC dievaluasi Cedar.

&#91;embedded content: alur keputusan otorisasi · 2 pemeriksaan, 2 hasil\]

- **Engine:** Cedar (crate `cedar-policy` 4.x, lisensi Apache-2.0), bahasa kebijakan permit/forbid dengan forbid selalu menang, validasi kebijakan terhadap skema, dan template kebijakan untuk parameter per tenant. Peran aktif dikirim sebagai parent entity principal; cakupan dan atribut sumber daya sebagai atribut entity.
- **Data RBAC tetap di PostgreSQL**, karena tinjauan simetris dan batasan SoD membutuhkan query relasional dan transaksi.
- **Port `Authorizer`** di lapisan application: handler hanya memanggil `authorize(principal, action, resource)`. Mengganti engine tidak mengubah kode domain.
- **Cache:** izin efektif per sesi disimpan di Dragonfly (`t:{tid}:authz:{session_id}`) dengan nomor versi `authz_epoch` per tenant. Perubahan peran, penugasan, atau kebijakan menaikkan epoch dan menyiarkan `authz_changed`: node membuang cache, koneksi WebSocket mengevaluasi ulang langganan kanalnya, dan frontend memuat ulang menu.
- **Performa (usulan):** keputusan p99 < 1 ms in-process. Simpan jawaban siswa memakai kebijakan siswa yang sederhana, sehingga tidak menambah latensi berarti pada target 10.1.
- **Audit:** setiap penolakan, dan setiap izin sensitif atau terkunci yang diizinkan, dicatat di `authz_decision_logs` (pelaku, peran aktif, aksi, sumber daya, keputusan, kebijakan penentu, mode). Divergensi mode `shadow` dicatat terpisah.
- **Gagal tertutup:** bila evaluasi kebijakan galat, aksi staf ditolak. Bila Dragonfly tidak tersedia, izin efektif dihitung langsung dari PostgreSQL.

### 3.7 Tinjauan akses simetris

Admin Sekolah dapat menjawab pertanyaan akses dari dua arah dengan biaya yang sama, dan setiap jawaban menunjukkan asal izinnya.

| Pertanyaan | Jawaban yang ditampilkan | Prio |
| --- | --- | --- |
| Siapa yang bisa melakukan X? | Izin → peran yang memberinya (langsung atau warisan) → user dan cakupan penugasannya → kebijakan yang membatasi | P0 |
| User Y bisa melakukan apa? | Izin efektif Y, dikelompokkan per peran, dengan asal (peran langsung, warisan dari peran mana, cakupan, masa berlaku) | P0 |
| Bisakah Y melakukan X pada Z sekarang? | Simulasi keputusan: diizinkan/ditolak, kebijakan penentu, dan alasannya | P0 |
| Siapa yang memakai izin sensitif dalam periode tertentu? | Rekap dari log keputusan dan audit | P1 |
| Apakah semua penugasan masih tepat? | Kampanye tinjauan per semester: setiap penugasan ditandai *tetap* atau *cabut*, hasil diekspor sebagai bukti audit UU PDP | P1 |

Halaman *Kontrol Akses* untuk Admin Sekolah berisi tab Peran, Penugasan, Batasan, Kebijakan, Tinjauan Akses, dan Simulasi; tab Tinjauan Akses dan Simulasi juga dapat dibuka peran Auditor (P1).

### 3.8 Adopsi bertahap

Symmetric RBAC lengkap hadir sejak Fase 0, sementara kebijakan ABAC dinyalakan bertahap lewat tiga mode per kebijakan per tenant, agar aturan baru tidak mengunci pengawas di tengah ujian.

- **`off`**: tidak dievaluasi.
- **`shadow`**: dievaluasi dan dicatat, tetapi tidak ditegakkan. Setiap keputusan yang berbeda dari mode aktif (*divergensi*) masuk log untuk ditinjau.
- **`enforce`**: ditegakkan.

Kebijakan baru berjalan dalam mode `shadow` minimal satu periode ujian sebelum `enforce`. Platform dapat mengembalikan satu kebijakan ke `shadow` untuk satu tenant tanpa deploy.

| Tahap | Isi | Fase roadmap | Syarat naik tahap |
| --- | --- | --- | --- |
| A. RBAC simetris inti | Katalog izin, peran sistem dan hierarki, penugasan bercakupan tenant, SSD, DSD, kardinalitas, aktivasi peran, API tinjauan dan simulasi; ABAC-01 s.d. 04 langsung `enforce` | F0 | Setiap rute API punya tes izin positif dan negatif; uji isolasi lintas tenant lulus |
| B. Kontekstual | Cakupan ujian/ruang/sesi, `proctor_scope`, ABAC-05 s.d. 07 (`shadow` dulu, lalu `enforce` per tenant) | F2 | Tidak ada divergensi yang tak terjelaskan selama satu periode ujian pilot |
| C. Dapat dikonfigurasi | Template kebijakan per tenant (nyala/mati + parameter), ABAC-08 dan 09, peran kustom, peran Auditor | Setelah GA (P1) | Simulasi dan tinjauan akses dipakai minimal satu tenant pilot |
| D. Tata kelola | Persetujuan empat mata (ABAC-10), kampanye tinjauan, laporan kepatuhan | P2 |  |

Tenant tidak menulis kebijakan bebas. Di Tahap C, Admin Sekolah hanya menyalakan, mematikan, dan mengisi parameter template yang sudah diuji platform.

### 3.9 Pemetaan peran dari v1.x

Setelah migrasi, setiap pengguna dapat melakukan persis hal yang sama seperti di v1.6; pembatasan baru hanya berlaku setelah sekolah mengubah pengaturannya.

| Role v1.x | Peran v2.0 | Catatan |
| --- | --- | --- |
| `admin` | Admin Sekolah | Akun `admin` utama menjadi Admin Sekolah pertama (kardinalitas minimal 1) |
| `operator` | Operator |  |
| `pengawas` (guru) | Guru + Proktor, cakupan tenant | `proctor_scope = all_exams`, sehingga perilakunya sama dengan v1.6 |
| `peserta` | Siswa |  |
| Matriks hak akses yang diubah sekolah | Izin pada peran yang sesuai | Kunci yang tidak dikenal dan izin yang kini terkunci dilaporkan di laporan migrasi |

Setelah migrasi, sekolah dapat beralih ke `assigned_only` dan memisahkan Guru dari Pengawas kapan saja tanpa bantuan platform.

## 4. Model multi-tenant

Satu tenant = satu satuan pendidikan (sekolah ber-NPSN), disimpan di satu database bersama dengan kolom `tenant_id` di setiap tabel dan Row-Level Security (RLS) PostgreSQL sebagai pagar terakhir. Yayasan yang menaungi beberapa sekolah dimodelkan sebagai *organisasi* di atas tenant, sehingga keputusan ini tidak mengunci model bisnis per yayasan.

### 4.1 Hierarki

- **Organisasi** (opsional): yayasan atau dinas. Memegang tagihan gabungan dan laporan lintas sekolah (read-only).
- **Tenant**: sekolah. Batas isolasi data, pengguna, kuota, domain, dan pengaturan.
- Semua entitas operasional (siswa, soal, ujian, jawaban, log) milik tepat satu tenant. Tidak ada data operasional yang dibagi lintas tenant di v2.0.

### 4.2 Isolasi data

- **Pola:** shared database, shared schema. Kolom `tenant_id uuid not null` di setiap tabel tenant, primary key `id uuid` (UUIDv7), indeks komposit diawali `tenant_id`.
- **RLS wajib:** setiap tabel tenant memakai `ENABLE` dan `FORCE ROW LEVEL SECURITY`. Role aplikasi tidak memiliki `BYPASSRLS` dan bukan pemilik tabel. Migrasi dijalankan role terpisah.
- **Konteks per request:** middleware membuka transaksi dan menjalankan `SET LOCAL app.tenant_id`. Query tanpa konteks tenant mengembalikan nol baris, bukan semua baris.
- **Lapis kedua di aplikasi:** repository Rust menerima `TenantId` sebagai tipe wajib (newtype), sehingga query tanpa tenant tidak dapat dikompilasi.
- **Tier dedicated (opsional, Enterprise):** tersedia sejak GA untuk paket Enterprise; tenant ditempatkan di database terpisah lewat `TenantConnectionResolver`, tanpa mengubah kode domain.

```sql
ALTER TABLE exam_participants ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_participants FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON exam_participants
  USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);
```

**Isolasi di luar PostgreSQL**

| Sumber daya | Cara isolasi |
| --- | --- |
| File (foto, gambar soal, audio, video) | Object storage S3-compatible dengan prefix `tenants/{tenant_id}/`, diakses lewat signed URL berumur pendek |
| DragonflyDB | Semua kunci diawali `t:{tenant_id}:`; kanal pub/sub juga |
| WebSocket | Koneksi terikat ke `tenant_id` dari tiket; server menolak langganan kanal tenant lain |
| Job latar | Setiap job membawa `tenant_id` dan memasang konteks RLS sebelum berjalan |
| Log & metrik | Label `tenant_id` di setiap log terstruktur dan metrik |

### 4.3 Identifikasi tenant dan domain

- **Domain utama:** `goschool.id` melayani halaman pendaftaran mandiri sekolah.
- **Subdomain bawaan tenant:** `{slug}.goschool.id` atau `{slug}.ezyverse.id` (misalnya `smapgri-cibinong.goschool.id`).
- **Domain kustom:** sekolah dapat memetakan domain sendiri (misalnya `cbt.namasekolah.sch.id`) dengan verifikasi CNAME/TXT dan sertifikat TLS otomatis (ACME on-demand di reverse proxy).
- **Resolusi:** header `Host` dipetakan ke tenant lewat cache Dragonfly (TTL 5 menit) dengan fallback ke tabel `tenant_domains`.
- **Token terikat tenant:** JWT memuat klaim `tid`. Request yang `Host`-nya mengarah ke tenant lain ditolak 401.
- Registri tenant dan akun terpisah dari SIM Sekolah, tetapi jalur integrasi disiapkan: NPSN unik menjadi kunci pemetaan tenant antar-produk, dan autentikasi dibangun di balik port penyedia identitas agar SSO (OIDC) dapat ditambahkan tanpa mengubah skema. **Username unik per tenant**, bukan global. Siswa dua sekolah boleh memiliki username yang sama.

### 4.4 Siklus hidup tenant

1. **Provisioning:** pendaftaran mandiri sekolah tersedia sejak GA (verifikasi email penanggung jawab dan NPSN unik, tanpa persetujuan Super Admin; tenant mulai sebagai trial), atau dibuat oleh Super Admin. Wizard mengisi profil sekolah, logo, kepala sekolah, zona waktu (WIB/WITA/WIT), jenjang, tahun ajaran aktif, lalu membuat admin pertama.
2. **Seed otomatis:** matriks hak akses bawaan, preset pesan teguran, jenis ujian umum, pengaturan keamanan bawaan.
3. **Trial → Aktif:** fitur penuh, kuota sesuai paket.
4. **Ditangguhkan:** login staf baca-saja, siswa tidak dapat memulai ujian baru. Ujian yang sedang berjalan tidak pernah diputus oleh penangguhan.
5. **Diakhiri:** ekspor data lengkap disediakan, lalu data dihapus permanen setelah masa retensi (usulan 30 hari).

### 4.5 Harga, paket, dan kuota

Tagihan dihitung **per siswa aktif per tahun ajaran**. Siswa aktif = jumlah tertinggi siswa berstatus aktif selama tahun ajaran, dicatat harian. Paket membedakan fitur dan batas teknis, bukan jumlah siswa. Angka di tabel masih usulan dan perlu divalidasi tim bisnis.

| Paket | Peserta serentak | Penyimpanan | AI esai | Domain kustom | DB dedicated |
| --- | --- | --- | --- | --- | --- |
| Starter | Sampai 60% siswa aktif | 10 GB | Kuota platform 2.000 jawaban/bulan, atau kunci milik sekolah | Tidak | Tidak |
| Pro | Sampai 100% siswa aktif | 50 GB | Kuota platform 10.000 jawaban/bulan, atau kunci milik sekolah | Ya | Tidak |
| Enterprise | Sesuai kontrak | Sesuai kontrak | Sesuai kontrak, atau kunci milik sekolah | Ya | Ya, sejak GA |

**Kunci AI (dua sumber).** Setiap tenant memakai kuota AI platform secara bawaan. Admin Sekolah dapat memasang kunci API milik sekolah (Gemini, OpenAI, atau Anthropic); selama kunci itu aktif, pemakaian ditagihkan penyedia ke sekolah dan tidak mengurangi kuota platform. Bila kunci sekolah gagal, sistem tidak beralih diam-diam ke kuota platform.

- **Kuota ditegakkan di server.** Jumlah siswa aktif tercatat harian; kelebihan di atas jumlah yang dibayar tidak memblokir import dan ditagihkan sebagai selisih di akhir tahun ajaran (usulan); melebihi peserta serentak memberi peringatan ke Super Admin, tidak menolak siswa yang sedang ujian.
- **Noisy neighbor:** rate limit per tenant (token bucket di Dragonfly) dan batas koneksi WebSocket per tenant.
- **Kalender kapasitas:** konsol platform menampilkan ujian terjadwal semua tenant per jam, untuk menskalakan node sebelum puncak.

### 4.6 Pengaturan per tenant

Nilai yang di-hardcode di v1.x menjadi pengaturan tenant: zona waktu, tahun ajaran aktif, jenjang dan tingkat kelas (SD I–VI, SMP VII–IX, SMA/SMK X–XII), daftar agama, KKM bawaan, batas pelanggaran (bawaan 5), toleransi simpan jawaban setelah waktu habis (bawaan 5 menit), `auto_submit_expired` (bawaan mati), penyedia AI, bahasa antarmuka, dan logo/warna.

## 5. Arsitektur dan tech stack

Backend Rust dengan Axum disusun sebagai modular monolith ber-Clean Architecture: satu binary API yang stateless dan bisa diperbanyak, satu binary worker, PostgreSQL sebagai satu-satunya sumber kebenaran, dan DragonflyDB untuk data sementara serta pub/sub realtime. "Auntum" pada permintaan ditafsirkan sebagai **Axum** (framework web dari ekosistem Tokio).

&#91;embedded content: arsitektur v2.0 · 3 klien, API + worker, 4 layanan data\]

Node API dan worker tidak menyimpan state, sehingga kapasitas ditambah cukup dengan menjalankan node baru di belakang reverse proxy.

### 5.1 Tech stack

| Lapisan | Pilihan | Catatan |
| --- | --- | --- |
| Bahasa & runtime | Rust stable (edition 2024), Tokio | Async penuh, satu runtime untuk HTTP, WebSocket, dan job |
| Web framework | Axum 0.8.x (terbaru 0.8.9) + tower-http | Middleware: tenant, auth, body limit, CORS, kompresi, tracing |
| Akses database | sqlx (PostgreSQL) | Query diperiksa saat kompilasi; migrasi berversi |
| Database | PostgreSQL (17/18) | RLS, partisi tabel jawaban dan log per bulan |
| Cache, sesi, pub/sub | DragonflyDB (protokol Redis) | Sesi, rate limit, presence, fan-out event antar-node |
| Object storage | S3-compatible swakelola di server sendiri (MinIO, Garage, atau SeaweedFS; dipilih di Fase 0) | Prefix per tenant, signed URL |
| Job latar | Antrean berbasis PostgreSQL (`FOR UPDATE SKIP LOCKED`) | Tahan restart; dipakai auto-submit, AI, import, export |
| Auth & kripto | JWT (access 12 jam sesuai v1.0.9, refresh 7 hari), argon2id | Hash bcrypt v1 diverifikasi lalu di-rehash saat login |
| Dokumen | calamine (baca Excel), rust\_xlsxwriter (tulis Excel) | Parser DOCX tetap di browser seperti v1.x; server memvalidasi ulang setiap soal hasil parse |
| API contract | OpenAPI 3.1 via utoipa | Klien TypeScript dihasilkan otomatis |
| Observability | tracing + OpenTelemetry, Prometheus, Grafana, Loki | Label `tenant_id` di setiap span |
| Frontend | React 19.3, Vite, TypeScript | React 19.3 rilis 9 Sep 2026 |
| Styling & komponen | Tailwind CSS v4, shadcn/ui flavor Base UI | Default shadcn sejak Juli 2026 |
| Template admin | TailAdmin React 2.5.x (terbaru 2.5.1) | 2.5.0 memakai `@base-ui/react`, TanStack Table v9, react-hook-form + zod, i18next-icu |
| State & data | TanStack Query, Zustand, Dexie (IndexedDB) | Dexie untuk antrean jawaban offline |
| PWA | vite-plugin-pwa (Workbox) | Pembaruan versi lewat prompt, bukan Ctrl+Shift+R |
| Konten | KaTeX, Markdown renderer, library `docx` (export) | Dibawa dari v1.x |
| Otorisasi | Symmetric RBAC di PostgreSQL + Cedar (crate cedar-policy 4.x, Apache-2.0) | Data peran, penugasan, dan batasan di PostgreSQL; kebijakan ABAC dievaluasi Cedar in-process (bagian 3.6) |

TailAdmin 2.5 dan shadcn/ui sama-sama berbasis Base UI, sehingga keduanya dapat hidup berdampingan tanpa dua pustaka primitif. Aturannya: TailAdmin menyediakan kerangka (sidebar, header, layout halaman, grafik), shadcn/ui menyediakan komponen interaktif, dan keduanya membaca token warna CSS yang sama.

### 5.2 Struktur Clean Architecture (workspace Cargo)

```text
crates/
  domain/          entitas, value object, aturan bisnis murni (tanpa I/O)
  application/     use case + port (trait): repository, publisher, clock, storage, ai
  infrastructure/  adapter: postgres (sqlx), dragonfly, s3, penyedia AI, email
  api/             axum: router, extractor (TenantCtx, AuthUser), DTO, gateway WebSocket
  worker/          runner job: auto-submit, koreksi AI, import/export, retensi
  migrator/        migrasi skema + ETL dari database v1.x
  shared/          error, ID, waktu ber-zona tenant, konfigurasi
```

- **Aturan dependensi:** `domain` tidak bergantung pada apa pun; `application` hanya pada `domain`; `infrastructure` dan `api` mengimplementasikan port. Diperiksa otomatis di CI (cargo-deny / aturan workspace).
- **Waktu otoritatif server:** semua perhitungan jendela ujian, durasi, keterlambatan, dan perpanjangan memakai port `Clock` dan zona waktu tenant (pengganti `getEffectiveExamWindow` berbasis WIB).
- **Dragonfly bukan penyimpan nilai:** apa pun yang memengaruhi nilai atau status peserta ditulis ke PostgreSQL dulu, baru disiarkan.
- **Idempoten:** submit, aksi massal, dan simpan jawaban menerima `Idempotency-Key` atau versi jawaban, sehingga kirim ulang dari antrean offline aman.

## 6. Kebutuhan fungsional

Setiap kebutuhan memiliki ID, prioritas, dan asal versi. **P0** = wajib saat GA (paritas v1.6 atau syarat multi-tenant), **P1** = penting dan menyusul segera setelah GA, **P2** = kandidat v2.x. Kolom *Asal* menunjuk rilis v1.x tempat perilaku itu pertama ditetapkan; perilaku tersebut menjadi spesifikasi acuan.

### 6.1 Konsol platform & tenant

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| PLT-01 | Super Admin membuat, mengubah, menangguhkan, dan mengakhiri tenant, dengan status trial / aktif / ditangguhkan / diakhiri | P0 | Baru |
| PLT-02 | Pendaftaran mandiri sekolah (tersedia saat GA, mulai sebagai trial) dan wizard onboarding: profil sekolah, NPSN, jenjang, zona waktu, tahun ajaran, logo, kepala sekolah, admin pertama | P0 | Baru |
| PLT-03 | Paket dan kuota (siswa aktif, peserta serentak, penyimpanan, AI) ditegakkan di server | P0 | Baru |
| PLT-04 | Impersonasi berizin: alasan wajib, maks. 60 menit, banner di layar, tercatat di audit platform dan audit tenant | P0 | Baru |
| PLT-05 | Ekspor data tenant lengkap (Excel/CSV + file media dalam ZIP) dan penghapusan permanen setelah retensi | P0 | Baru (UU PDP) |
| PLT-06 | Metrik penggunaan per tenant: siswa aktif, puncak peserta serentak, penyimpanan, pemakaian AI | P0 | Baru |
| PLT-07 | Domain kustom dengan verifikasi DNS dan TLS otomatis | P1 | Baru |
| PLT-08 | Kalender kapasitas: ujian terjadwal semua tenant per jam, dengan perkiraan peserta | P1 | Baru |
| PLT-09 | Pengumuman pemeliharaan ke staf tenant; jadwal pemeliharaan ditolak bila bentrok jendela ujian | P1 | Baru |
| PLT-10 | Penagihan per siswa aktif per tahun ajaran: faktur per tenant/organisasi (P1), payment gateway (P2) | P1 | Baru |

**Kriteria penerimaan kunci**

- Tenant yang ditangguhkan saat ada ujian berjalan: peserta yang sedang mengerjakan tetap bisa menyimpan jawaban dan mengumpulkan sampai waktunya habis; peserta baru tidak bisa memulai.
- Setiap sesi impersonasi menghasilkan entri audit yang terlihat oleh Admin Sekolah tenant tersebut.

### 6.2 Autentikasi, sesi, dan perangkat

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| AUTH-01 | Login per tenant (username + password). Pesan membedakan akun terkunci karena salah password dan diblokir karena pelanggaran ujian | P0 | v1.1.1 |
| AUTH-02 | 5 kali salah password mengunci akun 15 menit; buka kunci per akun, massal, dan untuk akun staf | P0 | v0.1.0, v1.1.1 |
| AUTH-03 | Satu perangkat aktif per siswa. Login kedua ditolak (`account_in_use`) selama perangkat pertama terhubung; login yang sah mengakhiri sesi lain | P0 | v1.2.0 |
| AUTH-04 | Pindah perangkat saat ujian (status berlangsung/diblokir) butuh izin pengawas. Izin berlaku 15 menit, sekali pakai, perangkat lama dikeluarkan, dicatat sebagai indikasi bukan strike | P0 | v1.2.0 |
| AUTH-05 | Ajukan Reset Login: kredensial tetap diperiksa, permintaan masuk ke Live Monitoring ujian siswa hari itu; tanpa ujian hari itu dijawab `login_reset_unavailable` | P0 | v1.5.0 |
| AUTH-06 | Modal *Menunggu Izin Pengawas* dengan penghitung waktu tunggu, coba ulang tiap 5 detik bertanda `auto_retry`; penolakan menutup modal dengan alasannya (`device_request_rejected`) | P0 | v1.5.0 |
| AUTH-07 | *Keluarkan sesi lama* dari notifikasi: memutus semua perangkat siswa tanpa mengubah status ujian; hanya untuk akun siswa | P0 | v1.4.2 |
| AUTH-08 | Identitas perangkat: ID acak per browser + label (misalnya "Chrome · Android") | P0 | v1.2.0 |
| AUTH-09 | Access token 12 jam, refresh token 7 hari; refresh token tidak dapat dipakai memanggil API; sesi dicabut menerima `force_logout` | P0 | v1.0.9, v1.1.1 |
| AUTH-10 | Buat password baru untuk Kartu Login; password lama langsung tidak berlaku. Password disimpan terenkripsi (bukan teks biasa) agar kartu dapat dicetak ulang, dan hanya dapat dibuka Admin dan Operator | P0 | v1.1.1 |
| AUTH-11 | "Ingat saya" hanya mengingat username, tidak lagi menyimpan password di localStorage | P0 | Perbaikan v0.1.0 |
| AUTH-12 | MFA (TOTP) opsional untuk Admin Sekolah dan wajib untuk peran platform | P1 | Baru |

**Kriteria penerimaan kunci**

- Siswa A di tenant X yang memakai token valid ke host tenant Y menerima 401, dan tidak ada query ke data tenant Y yang dijalankan.
- Izin pindah perangkat yang sudah dipakai sekali tidak bisa dipakai lagi, dan permintaan yang sudah dipakai tidak menghalangi permintaan berikutnya (aturan `requestStateOf`, v1.5.0).
- Tiga node API berbeda menangani login kedua siswa yang sama dalam 1 detik: tepat satu sesi tersisa aktif.

### 6.3 Data master

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| MST-01 | Siswa: NISN, nama, username, kelas, sesi, ruang, agama, foto, status aktif; tambah, edit, nonaktifkan, hapus | P0 | v0.4.0, v0.4.2 |
| MST-02 | Import Excel siswa dengan upsert berdasarkan username (NISN, nama, kelas, password, agama diperbarui); tidak dapat menimpa akun berperan lain; laporan baris gagal | P0 | v1.0.5, v1.1.1, v1.3.0 |
| MST-03 | Upload ZIP foto massal: nama file acak, batas ukuran per foto, perlindungan zip bomb, pesan galat yang menjelaskan penyebab | P0 | v1.1.1, v1.3.1 |
| MST-04 | Kelas: kode unik (otomatis kapital dan tanda hubung), jurusan, tingkat; pengelompokan mengikuti jenjang tenant | P0 | v0.4.0 |
| MST-05 | Form siswa: Kelas, Sesi, dan Ruang dipilih dari daftar yang bisa dicari; sesi/ruang baru bisa diketik; nilai lama yang tak ada di master tetap tampil | P0 | v1.6.0 |
| MST-06 | Sesi Ujian dan Ruang Ujian menjadi entitas master (nama, kapasitas, urutan alami), bukan diturunkan dari isian siswa | P0 | Baru |
| MST-07 | Tahun ajaran sebagai entitas; tepat satu aktif per tenant; dipakai kop dokumen | P0 | v1.6.0 |
| MST-08 | Guru dan staf: CRUD dan import Excel dengan upsert | P0 | v1.0.5 |
| MST-09 | Mata pelajaran dan Jenis Ujian (dengan kode, misalnya `PSAT`) | P0 | v0.4.9 |
| MST-10 | Tabel: pencarian, jumlah baris 10/25/50/100/Semua, Pilih Banyak dan aksi massal | P0 | v0.4.1, v1.4.0 |
| MST-11 | API impor data master dari sistem lain (SIM Sekolah, Dapodik ekspor) | P2 | Baru |

### 6.4 Bank soal

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| QB-01 | Paket soal dengan kode otomatis berpola `MAPEL-TINGKAT-JENIS-NNN` (misalnya `BING-X-PSAT-001`) dan kolom nama guru pembuat | P0 | v0.4.9 |
| QB-02 | Guru hanya melihat paket miliknya; Admin dan Operator melihat semua | P0 | v1.0.8 |
| QB-03 | Enam tipe soal: Pilihan Ganda, PG Kompleks, Benar/Salah, Benar/Salah Majemuk, Menjodohkan, Uraian | P0 | v1.2.1 |
| QB-04 | Editor: toolbar format, tempel gambar (Ctrl+V) langsung terunggah, pratinjau mengambang, rumus LaTeX (KaTeX) | P0 | v0.4.5, v1.1.0 |
| QB-05 | Wacana multimedia: gambar dengan lebar kustom, audio, video (file atau URL), LaTeX, statistik media; wacana tetap terpilih setelah simpan soal | P0 | v1.1.0, v1.1.1 |
| QB-06 | Upload media sampai 100 MB (audio mp3/wav/m4a/ogg/aac/flac, video mp4/webm/mov); SVG dan berkas berisi HTML/skrip ditolak lewat pemeriksaan magic bytes | P0 | v1.1.0, v1.1.1 |
| QB-07 | Soal PG, PG Kompleks, dan Benar/Salah tanpa kunci ditolak saat simpan, edit, dan import, dengan menyebut nomor soal; opsi jawaban kembar ditolak | P0 | v1.4.0 |
| QB-08 | Import DOCX (diparse di browser, divalidasi ulang di server): blok `[SOAL]`, soal bernomor, opsi sebaris/bertingkat, kunci menempel atau ringkasan di akhir, tabel di dalam soal, format tabel multi-kolom, deteksi tipe otomatis, B/S Majemuk (`= B` / `= S`) | P0 | v1.1.1, v1.4.0 |
| QB-09 | Deteksi duplikat saat import: *Sama persis* vs *Mirip*; pilihan Lewati Duplikat / Impor Semua / Batal; respons 409 `duplicates`; cek dan simpan dalam satu transaksi dengan kunci per paket | P0 | v1.4.0 |
| QB-10 | Export paket ke DOCX dalam format template import (round-trip), gambar tersemat, WebP/SVG dikonversi ke PNG, audio/video sebagai tautan | P0 | v1.4.1 |
| QB-11 | Filter Jenis Soal dan Tanpa Kunci Jawaban, badge *Tanpa Kunci*, banner jumlah | P0 | v1.4.0 |
| QB-12 | Paket terkunci setelah ada peserta mulai/selesai; urutan soal tetap stabil setelah soal disunting | P0 | v1.1.1, v1.2.0 |
| QB-13 | Import Excel soal | P0 | v0.3.0 |
| QB-14 | Ukuran gambar ikut kembali saat import ulang; baris berawalan "Rubrik:" / "Pembahasan:" di dalam pembahasan tidak lagi dibaca sebagai judul | P1 | Keterbatasan v1.4.1 |
| QB-15 | Berbagi paket ke guru lain dalam tenant yang sama (lihat atau salin) | P1 | Baru |
| QB-16 | Draft soal offline yang tersinkron saat online, memakai `duplicate_mode: skip` | P1 | v1.4.0 |

**Kriteria penerimaan kunci**

- Export lalu import ulang paket berisi 5–400 soal (termasuk soal bergambar dan B/S Majemuk) menghasilkan tipe, kunci, dan jumlah soal yang sama (uji v1.4.1 dijadikan tes otomatis).
- Dua tab yang mengimpor file sama ke paket yang sama secara bersamaan: tepat satu salinan soal tersimpan.
- Kunci jawaban (`is_correct`, pasangan menjodohkan) tidak pernah muncul di respons API siswa (SEC-001).

### 6.5 Manajemen ujian

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| EXM-01 | Buat/Edit ujian dalam dua tab (*Info & Penilaian*, *Jadwal & Peserta*): judul, mapel, jenis ujian, paket soal dari bank, durasi, KKM | P0 | v0.3.0, v0.4.5 |
| EXM-02 | Kartu pengaturan seragam: KKM, Acak Soal, Acak Opsi, Tampil Nilai, Tampil Token; keterangan sebagai tooltip; 5/3/2 kolom menurut lebar layar | P0 | v1.6.0 |
| EXM-03 | Token 6 digit otomatis. *Tampil Token* (`hide_token`, bawaan tampil) menentukan apakah token dikirim ke daftar ujian siswa; halaman konfirmasi tidak pernah menerima token | P0 | v1.1.1, v1.2.0, v1.6.0 |
| EXM-04 | 5 kali salah token memblokir percobaan token peserta itu selama 15 menit | P0 | v1.0.6 |
| EXM-05 | Peserta ditentukan dari kelas yang dipilih (berbasis ID kelas), dengan Pilih Semua / Batalkan Pilihan | P0 | v1.2.0, v1.4.0 |
| EXM-06 | Sesi ujian dengan waktu mulai/selesai per sesi, diurutkan alami (Sesi 1, 2, … 10) | P0 | v0.4.5 |
| EXM-07 | Potong Waktu Keterlambatan: durasi peserta dikurangi keterlambatan sejak sesi dimulai | P0 | v0.4.5 |
| EXM-08 | Peserta Khusus Agama (daftar agama dari pengaturan tenant; ejaan lain seperti Buddha, Konghucu, Protestan dikenali); tanda *Khusus {agama}* di daftar ujian | P0 | v1.3.0 |
| EXM-09 | Buat Remedial / Susulan: target otomatis (nilai < KKM, atau belum mengerjakan), daftar siswa dengan pencarian dan Pilih Banyak, judul dapat diedit (maks. 200 karakter), mewarisi paket, KKM, durasi, agama, dan Tampil Token, token baru | P0 | v0.4.9, v1.4.0, v1.6.0 |
| EXM-10 | Jendela waktu ditegakkan server: jawaban ditolak sebelum mulai, setelah durasi peserta habis (+ toleransi tenant), atau setelah jendela ujian; submit ditolak > 15 menit setelah jendela berakhir | P0 | v1.1.1 |
| EXM-11 | Mesin status peserta yang eksplisit (lihat di bawah); transisi di luar daftar ditolak | P0 | v1.1.1 |
| EXM-12 | Salin ujian ke tahun ajaran atau semester baru | P1 | Baru |

**Status peserta (EXM-11)**

&#91;embedded content: mesin status peserta · 5 status, 8 perpindahan\]

Perpindahan lain ditolak dengan `invalid_transition`; Keluarkan dari `selesai` tidak diizinkan, dan `sudah_login` ditentukan oleh presence (bagian 7.4).

### 6.6 Pengerjaan ujian siswa

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| STU-01 | Dashboard siswa tanpa sidebar: tab Akan Datang/Tersedia (bawaan), Berlangsung, Selesai, Semua; kartu ujian dengan token (bila diizinkan) dan lencana *Diblokir* | P0 | v0.2.0, v0.4.4, v1.6.0 |
| STU-02 | Konfirmasi ujian dengan isian token monospace dan peringatan tata tertib sebelum mulai | P0 | v0.2.0 |
| STU-03 | Halaman ujian: panel nomor soal yang dapat dilipat, tanda ragu-ragu (bisa dengan keyboard), timer, jam, foto siswa, label tipe soal | P0 | v0.2.x, v0.4.2, v1.1.1, v1.2.1 |
| STU-04 | Urutan soal dan opsi hasil acak disimpan di server per peserta, sehingga sama di perangkat mana pun | P0 | v1.2.0 |
| STU-05 | Simpan jawaban per soal lewat antrean berurutan per soal; setiap jawaban membawa nomor versi agar kiriman lama tidak menimpa yang baru | P0 | v1.5.0 |
| STU-06 | Jawaban offline disimpan di IndexedDB dan dikirim ulang saat koneksi pulih, saat halaman aktif lagi, dan tiap 10 detik; pita *"N jawaban belum tersimpan"* + *Kirim sekarang*; perangkat yang dikeluarkan mengirim dulu (maks. 3 detik) | P0 | v1.5.0 |
| STU-07 | Prefetch gambar dan media soal ke Cache API saat ujian dimulai | P0 | v0.4.9 |
| STU-08 | Ukuran tampilan soal A- / A / A+ (10% per klik, 50–300%), cubit dua jari, Ctrl + scroll, Ctrl + / – / 0; hanya kartu soal yang membesar; berfungsi di Safe Exam Browser | P0 | v1.5.0, v1.6.0 |
| STU-09 | Audio/video berganti dan berhenti otomatis saat pindah soal | P0 | v1.1.0 |
| STU-10 | Tambahan waktu dari pengawas langsung mengubah sisa waktu tanpa memuat ulang | P0 | v1.2.0 |
| STU-11 | Teguran pengawas tampil sebagai modal dengan bunyi; siswa menekan *Saya Mengerti* dan waktunya tercatat | P0 | v1.2.0 |
| STU-12 | Nilai akhir hanya ditampilkan bila *Tampil Nilai* aktif (ditegakkan server) | P0 | v1.1.1 |
| STU-13 | Dikeluarkan pengawas: keluar layar penuh, lepas wake lock, dialog penjelasan, lalu ke halaman login | P0 | v1.1.0 |
| STU-14 | Bahasa Indonesia dan Inggris (Norwegia dari v1.x dihapus); mode gelap | P0 | v1.0.5, v1.2.1 |
| STU-15 | Profil Saya tersedia offline | P1 | v0.4.2 |
| STU-16 | File konfigurasi Safe Exam Browser (.seb) per ujian dapat diunduh dari halaman admin | P1 | Baru |

**Kriteria penerimaan kunci**

- Koneksi siswa diputus 5 menit, siswa menjawab 10 soal, lalu koneksi pulih: 10 jawaban tersimpan di server dalam 15 detik, dan tidak ada jawaban yang tertimpa nilai lebih lama.
- Siswa pindah perangkat (dengan izin) di soal ke-20: urutan soal dan opsi di perangkat baru sama persis, dan semua jawaban tersimpan tampil.
- Jam perangkat siswa dimajukan 1 jam: sisa waktu tetap mengikuti server.

### 6.7 Anti-cheat

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| AC-01 | Layar penuh otomatis; deteksi keluar layar penuh, pindah tab/jendela, dan minimize; peringatan merah; tombol *Kembali* memulihkan layar penuh | P0 | v0.2.0, v0.4.7 |
| AC-02 | Strike dihitung di server; batas dari pengaturan tenant (bawaan 5); mencapai batas → status `diblokir` dan siswa keluar ke dashboard | P0 | v0.4.4, v0.4.7 |
| AC-03 | Riwayat pelanggaran tidak pernah dihapus: diaktifkan kembali menandai `resolved_at/by`, buka blokir menandai `unblocked_at/by`, strike dihitung ulang sejak buka blokir | P0 | v1.2.0 |
| AC-04 | Indikasi Fokus: deteksi API fokus yang dipalsukan ekstensi (`document.hidden`, `visibilityState`, `hasFocus`) dengan cek ulang tiap 30 detik, fokus hilang tanpa *blur*, halaman tak dirender > 5 detik; siswa diminta menonaktifkan ekstensi; bukan strike; maks. 100 per peserta | P0 | v1.4.0 |
| AC-05 | Status anti-cheat di perangkat siswa disinkronkan dengan server (misalnya setelah buka blokir) | P0 | v1.2.0 |
| AC-06 | Batas ukuran body dan rate limit per peserta untuk endpoint log pelanggaran | P0 | v1.1.1 |

### 6.8 Live Monitoring dan pengawasan

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| PRC-01 | Enam kartu ringkasan status (termasuk Belum Masuk, Sudah Masuk/Login, Sedang Ujian, Diblokir, Selesai), filter status/kelas, pencarian, tampilan kartu dan tabel, diperbarui realtime | P0 | v0.4.3, v1.2.0 |
| PRC-02 | Detail jawaban peserta sesuai urutan soal yang dilihat peserta, dengan status benar/salah per soal | P0 | v1.2.0 |
| PRC-03 | Peringatkan: pesan preset atau bebas; konfirmasi *Saya Mengerti* tercatat | P0 | v1.2.0 |
| PRC-04 | Tambah Waktu untuk satu atau semua peserta: preset 5/10/15/30 menit, maks. 120, alasan opsional maks. 200 karakter | P0 | v1.2.0 |
| PRC-05 | Buka blokir per peserta dan *Buka Semua Blokir* (daftar nama, Pilih Semua, laporan yang gagal) | P0 | v0.4.4, v1.4.0 |
| PRC-06 | Buka Kembali mode *Lanjutkan* dengan tambahan waktu (+5/+10/+15/+30); ditolak 409 `no_time_left` bila waktu habis dan tambahan kurang | P0 | v1.4.0 |
| PRC-07 | Paksa Kumpul per peserta (hanya yang sudah mulai) dan massal dari kartu *Sedang Ujian*: pencarian, Pilih Semua, persentase terjawab, konfirmasi kedua | P0 | v1.2.0, v1.5.0 |
| PRC-08 | Keluarkan (kick): status kembali `terjadwal`, semua sesi peserta diputus | P0 | v1.1.0 |
| PRC-09 | Panel *Siswa Login di Perangkat Lain*: permintaan pindah perangkat dan reset login dengan badge jenis; Setujui/Tolak Terpilih dengan konfirmasi; permintaan > 15 menit ditandai dan dilewati oleh Pilih Semua dan setujui massal | P0 | v1.5.0 |
| PRC-10 | Kumpulkan otomatis saat waktu habis (pengaturan tenant, bawaan mati): tiap menit mengumpulkan peserta `berlangsung`/`diblokir` yang waktunya habis > 2 menit, memakai jawaban tersimpan, dicatat "Sistem (waktu habis)" | P0 | v1.5.0 |
| PRC-11 | Sebelum sakelar PRC-10 dinyalakan, tampilkan jumlah peserta dari ujian lama yang akan langsung dikumpulkan dan minta konfirmasi | P0 | Perbaikan v1.5.0 |
| PRC-12 | Setiap aksi pengawas mencatat staf pelaku (unblock, aktifkan, peringatkan, paksa kumpul, tambah waktu, keputusan perangkat) | P0 | v1.2.0 |
| PRC-13 | Penugasan Pengawas/Proktor bercakupan ujian, ruang, atau sesi dan pengaturan proctor\_scope (Tahap B kontrol akses, dikerjakan di Fase 2 sebelum GA) | P0 | Baru |

### 6.9 Notifikasi staf

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| NTF-01 | Notifikasi pelanggaran sebagai kartu kecil di pojok kanan bawah: satu per siswa per ujian, nama pelanggaran yang mudah dipahami, hitungan *ke-n dari maks*, hilang setelah 7 detik kecuali siswa diblokir (bingkai merah + tautan buka blokir) | P0 | v1.4.2 |
| NTF-02 | Maks. 4 kartu tampil (diblokir didahulukan), sisanya "+N lainnya" dan *Tutup semua*; semua tetap tercatat di lonceng | P0 | v1.4.2 |
| NTF-03 | Notifikasi perangkat digabung dalam satu kartu daftar; percobaan berulang memperbarui baris; bunyi sekali per gelombang (paling sering tiap 10 detik); info tertutup sendiri setelah 20 detik, permintaan izin bertahan sampai ditangani | P0 | v1.4.2, v1.5.0 |
| NTF-04 | Kartu *Tindakan Sistem* per ujian (misalnya "188 ujian dikumpulkan otomatis") | P0 | v1.5.0 |
| NTF-05 | Lonceng notifikasi persisten per pengguna, dengan tautan langsung ke Live Monitoring ujian terkait | P0 | v1.2.0 |
| NTF-06 | Notifikasi hanya dikirim ke staf tenant yang sama; dengan PRC-13, hanya ke pengawas ujian/ruang terkait | P0 / P1 | Baru |

**Kriteria penerimaan kunci**

- 200 pelanggaran dari 200 siswa dalam 10 detik: layar staf menampilkan paling banyak 4 kartu, bunyi terdengar sekali, halaman di belakangnya tetap bisa dipakai.
- Auto-submit sistem berjalan tepat sekali per peserta meskipun ada 3 instance worker aktif.

### 6.10 Hasil dan penilaian

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| RES-01 | Penilaian otomatis untuk PG, PG Kompleks, Benar/Salah, B/S Majemuk, dan Menjodohkan berbasis ID opsi | P0 | v1.2.0 |
| RES-02 | Kegagalan membaca data saat submit menghasilkan galat dan dicoba ulang, tidak pernah menyimpan nilai 0 | P0 | v1.1.1 |
| RES-03 | Koreksi esai manual: filter per kelas dan per pertanyaan, skor tervalidasi terhadap bobot soal, catatan guru, nilai akhir dihitung ulang saat disimpan | P0 | v0.4.6, v1.1.1 |
| RES-04 | Auto-grade esai dengan AI (Gemini, OpenAI, Anthropic; model dapat dipilih): saran skor + umpan balik, guru tetap yang menyimpan; berjalan sebagai job latar; dibatasi sakelar dan kuota tenant | P0 | v0.4.6, v1.0.4 |
| RES-05 | Hitung Ulang Nilai setelah kunci diperbaiki: semua peserta selesai dihitung ulang, jawaban dan nilai esai tidak berubah | P0 | v1.4.0 |
| RES-06 | Daftar nilai peserta: pencarian, filter kelas dan status (termasuk *Belum Mengerjakan*), kartu rekap | P0 | v0.4.3, v0.4.5 |
| RES-07 | Ekspor Excel berkop: "DAFTAR NILAI \[JENIS UJIAN\] BERBASIS KOMPUTER", nama sekolah, KODE SOAL, MAPEL, KELAS; nama file rapi; pemilih kelas berkelompok | P0 | v1.1.0, v1.2.0, v1.3.0 |
| RES-08 | Analisis Nilai dan Analisis Butir Soal (tingkat kesukaran, daya beda, efektivitas pengecoh) | P0 | v1.2.0 |
| RES-09 | Ekspor daftar siswa yang belum mengerjakan untuk laporan kehadiran | P0 | v0.4.5 |
| RES-10 | Rekap nilai lintas ujian per siswa dan per kelas (leger) | P1 | Baru |

### 6.11 Administrasi dan cetak

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| ADM-01 | Menu Administrasi: Kartu Login (Admin/Operator), Daftar Hadir, Berita Acara | P0 | v1.3.0 |
| ADM-02 | Pratinjau seukuran kertas dengan batas halaman; dialog cetak hanya terbuka lewat tombol Cetak | P0 | v1.3.0 |
| ADM-03 | Pilih banyak kelas (berkelompok per tingkat, dapat dicari); cetak per kelas atau per ruang, satu lembar per kelas/ruang; pratinjau satu kelas lewat ikon mata | P0 | v1.3.0 |
| ADM-04 | Berita Acara diisi sebelum dicetak: waktu, penanggung jawab (kepala sekolah), proktor, pengawas, peserta tidak mengerjakan (tombol Cari), catatan; yang belum diisi tidak dapat dicetak | P0 | v1.3.0 |
| ADM-05 | Urutan cetak: per kelas menurut abjad nama; per ruang menurut kelas lalu nama | P0 | v1.6.0 |
| ADM-06 | Kop seragam: logo, judul, jenis ujian, nama sekolah, **TAHUN AJARAN** dari entitas tahun ajaran; margin 2 cm atas/bawah, 1 cm kiri/kanan; Kartu Login berjarak 3 mm, kop kapital | P0 | v1.3.0, v1.6.0 |
| ADM-07 | Guru/Pengawas dapat mencetak Daftar Hadir dan Berita Acara memakai endpoint profil sekolah terbatas | P0 | v1.3.1 |
| ADM-08 | Ukuran kertas A4 dan F4 dapat dipilih | P1 | Baru |
| ADM-09 | Dokumen PDF dibuat di server untuk diunduh dan diarsipkan | P2 | Baru |

### 6.12 Laporan pelanggaran dan audit

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| AUD-01 | Laporan Pelanggaran per ujian: satu linimasa untuk pelanggaran, Indikasi Fokus, teguran, paksa kumpul (staf atau sistem), tambah waktu, dan perpindahan perangkat; filter jenis, kelas, peserta; ekspor Excel | P0 | v1.2.0, v1.4.0, v1.5.0 |
| AUD-02 | Audit log tenant: login staf, perubahan data master, pengaturan, hak akses, ekspor data, impersonasi platform | P0 | Baru |
| AUD-03 | Riwayat login per pengguna (waktu, perangkat, IP) | P0 | v1.1.1 |
| AUD-04 | Retensi log sesuai kebijakan tenant dan paket | P1 | Baru |

### 6.13 Pengaturan tenant

| ID | Kebutuhan | Prio | Asal |
| --- | --- | --- | --- |
| SET-01 | Profil sekolah (nama, logo, alamat, kota, telepon) dan kepala sekolah (nama, NIP, tanda tangan/stempel) | P0 | v1.2.0, v1.3.1 |
| SET-02 | Keamanan: batas strike, toleransi waktu, Kumpulkan otomatis saat waktu habis, kebijakan password | P0 | v1.5.0 |
| SET-03 | AI: sumber kunci (kuota platform bawaan atau kunci milik sekolah), penyedia, model, API key tulis-saja (terenkripsi), sakelar aktif, kuota harian, batas peran, system prompt | P0 | v1.0.3, v1.0.4, v1.1.1 |
| SET-04 | Kontrol akses (bagian 3): peran dan hierarki, penugasan bercakupan, batasan, kebijakan kontekstual, tinjauan akses, dan simulasi; hanya dapat diubah Admin Sekolah | P0 | v1.1.1 |
| SET-05 | Pengguna sistem: kelola admin/operator/guru; proteksi hapus akun sendiri, admin utama, dan admin aktif terakhir; halaman tetap terbuka walau ada data akun tidak lengkap | P0 | v1.2.1 |
| SET-06 | Preset pesan teguran pengawas | P0 | v1.2.0 |
| SET-07 | Tampilan per tenant: warna aksen, logo login, bahasa bawaan | P1 | Baru |

**Kriteria penerimaan kunci**

- Kunci jawaban soal no. 7 diperbaiki setelah 300 peserta selesai: Hitung Ulang Nilai memperbarui 300 nilai, nilai esai yang sudah dikoreksi tidak berubah, dan aksinya tercatat di audit.
- Akun Guru mencetak Daftar Hadir satu ruang: kop, logo, dan tanda tangan kepala sekolah tampil, tanpa akses ke pengaturan sekolah lainnya.

## 7. Desain realtime

Realtime memakai WebSocket di setiap node API, dengan pub/sub DragonflyDB untuk menyebarkan event antar-node, sehingga node bisa ditambah tanpa sticky session. Pub/sub bersifat *fire-and-forget*: pesan yang terkirim saat klien terputus hilang, jadi setiap state penting juga bisa dibaca ulang lewat REST.

### 7.1 Koneksi dan autentikasi

- Klien meminta tiket sekali pakai `POST /api/v1/ws/ticket` (TTL 30 detik di Dragonfly), lalu membuka `wss://{host-tenant}/ws?ticket=…`. JWT tidak pernah dikirim di URL, dan query string tidak dicatat di log (pelajaran v1.1.1).
- Koneksi terikat ke `tenant_id`, `user_id`, peran, dan `session_id`. Langganan ke kanal tenant lain atau ujian yang tidak berhak ditolak.
- Frame dari klien dibatasi: `ping`, `subscribe`/`unsubscribe` (staf, ke ujian tertentu), dan `ack`. Aksi lain lewat REST.
- Halaman login yang menunggu izin pengawas tetap memakai polling 5 detik (belum ada sesi), seperti v1.5.0.

### 7.2 Kanal

| Kanal Dragonfly | Penerima | Isi utama |
| --- | --- | --- |
| `t:{tid}:user:{uid}` | Satu pengguna (semua tab/perangkatnya) | `force_logout`, `kick`, teguran, tambah waktu, paksa kumpul, buka blokir |
| `t:{tid}:exam:{eid}:staff` | Staf yang membuka Live Monitoring ujian itu | Progres, status, pelanggaran, indikasi fokus, permintaan perangkat |
| `t:{tid}:exam:{eid}:students` | Semua peserta ujian itu | Tambah waktu massal, ujian ditutup |
| `t:{tid}:staff` | Semua staf tenant yang online | Notifikasi perangkat, pelanggaran, Tindakan Sistem (lonceng) |
| `platform:broadcast` | Semua staf semua tenant | Pengumuman pemeliharaan |

### 7.3 Katalog event

| Event | Kanal | Pemicu | Asal |
| --- | --- | --- | --- |
| `force_logout` | user | Login di perangkat lain disetujui, sesi dicabut | v0.1.0, v1.2.0 |
| `kick` | user | Pengawas menekan Keluarkan | v1.1.0 |
| `proctor_warning` | user | Peringatkan | v1.2.0 |
| `time_extension` | user / students | Tambah Waktu, Buka Kembali dengan waktu | v1.2.0, v1.4.0 |
| `force_submitted` | user | Paksa kumpul staf atau sistem | v1.2.0, v1.5.0 |
| `unblocked`, `reopened` | user | Buka blokir, Buka Kembali | v0.4.4, v1.4.0 |
| `participant_progress` | exam staff | Jawaban tersimpan (digabung, lihat 7.4) | v1.2.0 |
| `participant_status` | exam staff | Perubahan status peserta | v1.2.0 |
| `violation` | exam staff + staff | Pelanggaran dan strike | v1.4.2 |
| `focus_indicator` | exam staff | Indikasi Fokus | v1.4.0 |
| `device_event` | staff + exam staff | Login ditolak, minta pindah perangkat, minta reset login, pindah berhasil | v1.2.0, v1.4.2, v1.5.0 |
| `system_notice` | staff + exam staff | Auto-submit massal | v1.5.0 |
| `maintenance_notice` | platform | Jadwal pemeliharaan | Baru |

Setiap event membawa amplop `{type, tenant_id, topic, seq, at, data}`. `seq` naik per kanal (`INCR` di Dragonfly); klien yang melihat lompatan `seq` mengambil snapshot lewat REST.

### 7.4 Skala dan ketahanan

- **Tulis dulu, siarkan kemudian.** Event yang mencerminkan perubahan state di-`PUBLISH` hanya setelah transaksi PostgreSQL commit.
- **Langganan ber-refcount per node.** Node hanya `SUBSCRIBE` ke kanal yang punya penerima lokal, lalu meneruskan ke socket lokal.
- **Penggabungan progres.** Progres per peserta digabung maksimal 1 event per 2 detik, dan staf menerima `progress_batch` tiap 1 detik, agar 1.000 siswa yang menjawab bersamaan tidak membanjiri layar pengawas.
- **Presence.** Heartbeat klien tiap 15 detik memperbarui kunci `t:{tid}:presence:{uid}` (TTL 45 detik), dasar status *Sudah Masuk/Login*.
- **Satu perangkat aktif.** Kunci `t:{tid}:session:{uid}` berisi perangkat aktif, diubah secara atomik (skrip Lua) saat login atau persetujuan pindah perangkat.
- **Backpressure.** Antrean keluar per koneksi dibatasi (usulan 256 pesan). Bila penuh, koneksi ditutup dengan kode 4008 dan klien menyambung ulang lalu mengambil snapshot.
- **Reconnect.** Backoff eksponensial dengan jitter. Saat deploy, node mengirim `reconnect_hint` dan mengosongkan koneksi bertahap agar tidak terjadi lonjakan serentak.
- **Batas per tenant.** Jumlah koneksi WebSocket per tenant dibatasi sesuai paket.
- **Ketersediaan Dragonfly.** Replika dengan failover. Bila Dragonfly tidak tersedia, simpan jawaban dan submit tetap berjalan (PostgreSQL), sementara realtime menurun ke polling 10 detik.

## 8. Model data inti

Skema v2.0 mempertahankan nama tabel v1.x sejauh mungkin agar migrasi dan pemahaman tim mudah, dengan tiga perubahan sistematis: `tenant_id` di setiap tabel tenant, ID UUIDv7, dan nilai bebas (sesi, ruang, tahun ajaran) menjadi entitas.

**Konvensi:** setiap tabel tenant punya `tenant_id`, `id`, `created_at`, `updated_at`; tabel yang bisa dihapus pengguna memakai `deleted_at` (soft delete); foreign key selalu menyertakan `tenant_id` (FK komposit) agar baris tidak bisa menunjuk ke tenant lain.

| Domain | Tabel | Kolom/aturan penting |
| --- | --- | --- |
| Platform (tanpa RLS) | `organizations`, `tenants`, `tenant_domains`, `plans`, `subscriptions`, `platform_users`, `platform_audit_logs`, `impersonation_sessions` | `tenants.status`, `timezone`, `education_level`, `settings jsonb`; domain unik global |
| Identitas | `users`, `sessions`, `login_logs`, `devices`, `device_change_requests` | `users(tenant_id, username)` unik; `role`; `password_hash` (argon2id/bcrypt lama); password Kartu Login siswa terenkripsi dengan kunci per tenant; `sessions.device_id`, `device_label`; `device_change_requests.kind` (`device_change` \| `login_reset`), `status`, `expires_at`, `used_at` |
| Hak akses | `role_permissions` | `permissions (katalog global), roles, role_hierarchy (DAG, cek siklus), role_permissions, user_role_assignments (scope_type, scope_ref, valid_from, valid_until, granted_by), session_active_roles, sod_constraints, authz_policies (template, parameter, mode), authz_decision_logs (dipartisi per bulan)`; kunci `modul:aksi` |
| Master | `academic_years`, `classes`, `subjects`, `exam_types`, `exam_session_slots`, `rooms`, `students`, `staff_profiles` | `classes.class_code` unik per tenant, `grade_level`, `major`; `students.nisn`, `religion`, `class_id`, `session_slot_id`, `room_id`, `photo_asset_id` |
| Konten | `question_packages`, `passages`, `questions`, `question_options`, `question_pairs`, `question_statements`, `media_assets` | `questions.type` (6 tipe), `content` (Markdown), `sort_order` stabil; `question_options.is_correct` tidak pernah dikirim ke siswa; `media_assets.storage_key` berprefix tenant |
| Ujian | `exams`, `exam_classes`, `exam_session_windows`, `exam_questions` | `exams.hide_token`, `religion_filter`, `kkm`, `shuffle_questions`, `shuffle_options`, `show_score`, `late_cut`, `token`, `parent_exam_id` + `kind` (utama/remedial/susulan) |
| Pelaksanaan | `exam_participants`, `participant_question_orders`, `answers` | `exam_participants.status`, `started_at`, `finished_at`, `strike_reset_at`; `answers(tenant_id, participant_id, question_id)` unik + `version` monoton; `answers` dipartisi per bulan |
| Pengawasan | `exam_violations`, `exam_focus_indicators`, `exam_warnings`, `exam_time_extensions`, `exam_force_submits`, `exam_reports` | `exam_violations.resolved_at/by`, `unblocked_at/by`; `exam_force_submits.actor_type` (staf \| sistem) + `reason`; `exam_reports` unik per (ujian, jenis grup, kunci grup) |
| Penilaian | `essay_grades`, `ai_grading_jobs`, `score_recalculations` | Skor esai tervalidasi terhadap bobot; jejak saran AI disimpan terpisah dari nilai final |
| Operasional | `notifications`, `audit_logs`, `jobs`, `idempotency_keys`, `tenant_usage_daily` | `jobs` dengan `run_at`, `locked_by`, `attempts`; `tenant_usage_daily` untuk kuota dan tagihan |

**Indeks dan partisi**

- Indeks komposit diawali `tenant_id`, misalnya `exam_participants(tenant_id, exam_id, status)` dan `answers(tenant_id, participant_id)`.
- `answers`, `exam_violations`, `audit_logs`, dan `login_logs` dipartisi per bulan untuk menjaga ukuran indeks dan mempermudah retensi.
- Kolom teks biasa `plain_password` dari v1.x diganti `students.card_password_enc`: password Kartu Login disimpan terenkripsi (envelope encryption, kunci per tenant) agar kartu dapat dicetak ulang dengan password yang sama. Hanya Admin dan Operator yang dapat mendekripsinya, dan setiap pembukaan tercatat di audit.

## 9. Katalog API

API REST berprefix `/api/v1`, berformat JSON, dan didokumentasikan sebagai OpenAPI 3.1 yang dihasilkan dari kode. Tenant selalu ditentukan dari host dan token, tidak pernah dari parameter URL, sehingga endpoint tenant tidak memuat `tenant_id`.

**Konvensi**

- Galat: `{"code": "<kode_mesin>", "message": "<teks untuk pengguna>", "details": {}}`. 422 untuk validasi, 409 untuk konflik state, 403 untuk hak akses, 429 untuk rate limit/kuota.
- Paginasi berbasis cursor (`?cursor=&limit=`), kecuali opsi *Semua* pada tabel kecil.
- `Idempotency-Key` wajib pada submit, aksi massal, import, dan pembuatan ujian Remedial/Susulan.
- Aksi massal mengembalikan `{processed: [...], skipped: [{id, reason}]}`, sesuai pola v1.4.0–v1.5.0.
- Operasi panjang (import, export, AI, hitung ulang besar) mengembalikan `202` + `job_id`, dan progresnya disiarkan lewat WebSocket.

**Kode galat yang dibawa dari v1.x dan yang baru**

| Kode | HTTP | Arti |
| --- | --- | --- |
| `account_in_use` | 403 | Akun siswa aktif di perangkat lain |
| `device_approval_pending` | 403 | Menunggu izin pengawas untuk pindah perangkat |
| `login_reset_pending` | 403 | Permintaan reset login sedang menunggu |
| `login_reset_unavailable` | 403 | Siswa tidak punya ujian hari ini; hubungi pengawas |
| `device_request_rejected` | 403 | Permintaan ditolak; alasan di `details` |
| `no_time_left` | 409 | Buka Kembali tanpa tambahan waktu yang cukup |
| `duplicates` | 409 | Import berisi soal duplikat; daftar di `details` |
| `invalid_transition` | 409 | Perubahan status peserta tidak sah |
| `package_locked` | 409 | Paket soal sudah dikerjakan peserta |
| `token_rate_limited` | 429 | 5 kali salah token; coba lagi setelah 15 menit |
| `quota_exceeded` | 429 | Kuota paket tenant terlampaui |
| `tenant_suspended` | 403 | Tenant ditangguhkan |

**Endpoint utama**

| Grup | Method & path | Hak |
| --- | --- | --- |
| Platform | `GET/POST /platform/tenants`, `PATCH /platform/tenants/:id` | Super Admin |
| Platform | `POST /platform/tenants/:id/impersonate`, `GET /platform/tenants/:id/usage`, `POST /platform/tenants/:id/export` | Super Admin / Support |
| Platform | `GET /platform/capacity?from=&to=` | Super Admin |
| Auth | `POST /auth/login` (`device_id`, `device_label`, `request_reset`, `auto_retry`), `POST /auth/refresh`, `POST /auth/logout`, `GET /auth/me` | Publik / login |
| Auth | `POST /ws/ticket` | Login |
| Master | `/admin/students` (CRUD), `POST /admin/students/import`, `POST /admin/students/photos` (ZIP) | `master:*` |
| Master | `/admin/classes`, `/admin/subjects`, `/admin/exam-types`, `/admin/rooms`, `/admin/session-slots`, `/admin/academic-years` | `master:*` |
| Akun siswa | `POST /admin/students/:id/end-session`, `POST /admin/students/credentials/reset`, `POST /admin/users/unlock` | `exams:edit`, `credentials:reset` |
| Bank soal | `/admin/question-packages` (CRUD), `/admin/question-packages/:id/questions`, `/admin/passages`, `POST /admin/media` | `questions:*` |
| Bank soal | `POST /admin/question-packages/:id/questions/bulk` (`format`: docx/xlsx, diparse di browser, `duplicate_mode`: ""/skip/all) | `questions:edit` |
| Ujian | `/admin/exams` (CRUD), `POST /admin/exams/:id/derive` (remedial/susulan) | `exams:*` |
| Monitoring | `GET /admin/exams/:id/participants`, `GET /admin/exams/:id/participants/:pid/answers` | `exams:view` |
| Aksi pengawas | `POST /admin/exams/:id/participants/:pid/{warn,kick,unblock,reopen,force-submit}` | `exams:edit` |
| Aksi massal | `POST /admin/exams/:id/participants/unblock-all`, `POST /admin/exams/:id/participants/force-submit-all`, `POST /admin/exams/:id/extend-time` | `exams:edit` |
| Perangkat | `GET /admin/exams/:id/device-requests`, `POST /admin/exams/:id/device-requests/decide` | `exams:edit` |
| Laporan | `GET /admin/exams/:id/violations`, `GET /admin/exams/:id/focus-indicators` | `violations:view` |
| Hasil | `GET /admin/exams/:id/results`, `POST /admin/exams/:id/recalculate-scores`, `PUT /admin/exams/:id/essay-grades/:aid`, `POST /admin/exams/:id/ai-grade` | `analytics:*` |
| Administrasi | `GET/PUT /admin/exams/:id/reports`, `GET /admin/school-profile` | `administration:*` |
| Pengaturan | `GET/PUT /admin/settings`, `GET/PUT /admin/permissions`, `/admin/system-users` | Admin |
| Siswa | `GET /student/exams`, `POST /student/exams/:id/start` (token), `GET /student/exams/:id/paper`, `GET /student/exams/:id/state` | Siswa |
| Siswa | `PUT /student/exams/:id/answers/:qid` (`version`), `POST /student/exams/:id/answers/sync`, `POST /student/exams/:id/submit` | Siswa |
| Siswa | `POST /student/exams/:id/violations`, `POST /student/exams/:id/indicators`, `POST /student/exams/:id/warnings/:wid/ack` | Siswa |
| Jobs | `GET /jobs/:id` | Pemilik job |
| Kontrol akses | GET /admin/access/permissions, GET/POST/PATCH /admin/access/roles, PUT /admin/access/roles/:id/permissions, PUT /admin/access/roles/:id/parents | access:manage |
| Kontrol akses | GET/POST/DELETE /admin/access/assignments, GET /admin/access/constraints, GET/PATCH /admin/access/policies (mode off/shadow/enforce, parameter) | access:manage |
| Tinjauan akses | GET /admin/access/review/permissions/:key, GET /admin/access/review/users/:id, POST /admin/access/simulate, GET /admin/access/divergences | access:review |
| Sesi | GET /auth/session/roles, PUT /auth/session/roles (aktivasi peran, dicek DSD) | Login |

`GET /student/exams/:id/paper` mengembalikan soal dalam urutan milik peserta, tanpa `is_correct` dan tanpa pasangan kunci menjodohkan (pasangan kanan diacak dengan seed rahasia per peserta).

## 10. Kebutuhan non-fungsional

Baseline keamanan adalah OWASP ASVS 4.0 Level 2, dan semua perbaikan audit v1.1.1 (SEC-001 sampai SEC-011, LOGIC-003 sampai LOGIC-008) menjadi tes regresi wajib di v2.0.

### 10.1 Performa dan skala (target usulan)

| Aspek | Target |
| --- | --- |
| Simpan jawaban | p95 < 150 ms, p99 < 400 ms pada 10.000 peserta serentak |
| Login massal | 3.000 login dalam 60 detik tanpa galat (awal sesi ujian) |
| Buka halaman ujian (`/paper`) | p95 < 500 ms untuk 50 soal tanpa media |
| Event realtime ke pengawas | p95 < 1 detik |
| Bundle halaman ujian siswa | < 250 KB gzip JS awal; modul berat (docx, ekspor, grafik) dimuat terpisah |
| Pool koneksi database | Dapat diatur per node (pengganti `DB_MAX_OPEN_CONNS`/`DB_MAX_IDLE_CONNS`); PgBouncer mode transaksi kompatibel dengan `SET LOCAL` |
| Node API | Stateless; skala horizontal di belakang load balancer |

### 10.2 Keamanan

- **Integritas ujian:** kunci jawaban tidak pernah dikirim ke perangkat siswa; token ujian tidak dikirim ke halaman konfirmasi; peserta tidak terdaftar tidak dapat membaca data ujian; semua batas waktu ditegakkan server.
- **Akun:** tidak ada password bawaan; admin awal dari variabel lingkungan atau password acak sekali tampil; secret JWT ≥ 32 karakter wajib di produksi; hash password ditolak sebagai input.
- **Web:** cookie `SameSite=Strict`, body `text/plain` ditolak pada request yang mengubah data, batas ukuran body per endpoint, timeout header HTTP, header keamanan (`X-Frame-Options`, `nosniff`, `Referrer-Policy`, CSP `frame-ancestors`).
- **Upload:** pemeriksaan magic bytes, SVG/HTML/skrip ditolak, file disajikan dari domain/prefix terpisah dengan `Content-Security-Policy: sandbox`.
- **Rahasia tenant:** API key AI milik sekolah dan password Kartu Login siswa dienkripsi (envelope encryption, kunci per tenant), tulis-saja di API.
- **Isolasi tenant:** uji otomatis di CI yang mencoba membaca, menulis, dan berlangganan lintas tenant untuk setiap endpoint; pentest eksternal sebelum GA.
- **Supply chain:** `cargo audit`, `cargo deny`, `npm audit`, SBOM per rilis.

### 10.3 Privasi dan UU PDP

- Sekolah berperan sebagai pengendali data, platform sebagai prosesor; perjanjian pemrosesan data (DPA) disetujui saat onboarding.
- Sebagian besar siswa adalah anak; data yang dikumpulkan dibatasi pada yang dibutuhkan ujian (minimisasi). Agama hanya dipakai untuk filter peserta ujian agama.
- Data disimpan di server sendiri yang berlokasi di Indonesia.
- Hak subjek data dilayani lewat Admin Sekolah: ekspor data siswa dan penghapusan.
- Retensi bawaan (usulan): jawaban dan log pelanggaran 2 tahun ajaran, log login 1 tahun, lalu dihapus otomatis kecuali tenant memperpanjang.
- Pemberitahuan insiden ke sekolah terdampak dalam batas waktu yang diatur regulasi (tanpa menunda).

### 10.4 Ketersediaan dan pemulihan

- Ketersediaan 99,9% pada jendela ujian terjadwal. Karena memakai server sendiri, syarat minimum (usulan): dua host fisik atau lebih, UPS dengan genset, dan dua jalur internet dari penyedia berbeda; pemeliharaan hanya di luar jendela ujian semua tenant.
- PostgreSQL: primary + replika di host fisik berbeda, backup PITR, uji restore bulanan; salinan backup terenkripsi disimpan di lokasi kedua di luar ruang server utama. RPO ≤ 5 menit, RTO ≤ 30 menit (usulan).
- Pemulihan satu tenant tanpa memengaruhi tenant lain lewat ekspor/impor logis per tenant.
- Deploy rolling tanpa downtime; migrasi skema bersifat *expand-contract* agar node versi lama dan baru dapat berjalan bersamaan.

### 10.5 Ketahanan offline

- Siswa yang sudah memuat soal dapat terus menjawab saat offline; jawaban dikirim ulang otomatis (STU-06).
- Submit saat offline diantrekan dan dikirim begitu online, selama masih dalam toleransi server.
- Ujian penuh tanpa server (offline total sejak awal) di luar lingkup v2.0.

### 10.6 Observability

- Log terstruktur JSON dengan `tenant_id`, `user_id`, `request_id`; tanpa password, token, atau isi jawaban.
- Metrik per tenant: request, galat, latensi, koneksi WebSocket, antrean job, kuota.
- Alert: lonjakan galat simpan jawaban, antrean job tertunda > 2 menit saat jam ujian, replikasi tertinggal, Dragonfly tidak tersedia.

## 11. Frontend dan UX

Frontend tetap satu aplikasi React/Vite dengan tiga area yang di-split per route, agar siswa hanya mengunduh kode halaman ujian yang ringan, sementara staf mendapat kerangka TailAdmin lengkap.

| Area | Pengguna | Kerangka | Catatan |
| --- | --- | --- | --- |
| `/exam` | Siswa | Layout ringan tanpa sidebar (bukan TailAdmin) | PWA, offline, Safe Exam Browser; target bundle di 10.1 |
| `/admin` | Staf sekolah | TailAdmin 2.5 (sidebar, header, halaman) + shadcn/ui | Tabel berat memakai TanStack Table v9 dari TailAdmin |
| `/platform` | Tim platform | TailAdmin 2.5 | Dilayani hanya di domain platform, bukan domain tenant |

### 11.1 Struktur kode

```text
src/
  app/            router, provider (Query, tema, i18n), guard peran
  features/       per modul: students, question-bank, exams, monitoring, results, administration, settings, platform
    <fitur>/      api.ts (klien OpenAPI), hooks, components, pages, schema.ts (zod)
  shared/ui/      komponen shadcn/ui (Base UI) + komponen komposit
  shared/lib/     ws-client, offline-queue (Dexie), zoom, print, tenant-theme
  layouts/        TailAdmin shell, exam shell, print shell
```

### 11.2 Design system

- Satu set token CSS (warna, radius, spacing) dipakai TailAdmin dan shadcn/ui; tema terang/gelap dan warna aksen per tenant hanya mengubah token.
- Komponen komposit dari v1.x dibangun ulang di atas shadcn/ui dan dipertahankan namanya: `SearchableSelect` (dengan `allowCustom`), `SettingCard`, `BulkSelectControls`, `SelectAllButton`, `ClassGroupPicker`, `ViolationToastStack`, `DeviceNoticeCard`, `SystemNoticeCard`, `ApprovalWaitingModal`, `ResetLoginModal`.
- Gaya visual v2.0 meneruskan arah v1.1.1: efek dekoratif (blur, glow, gradien berlebihan) tidak dipakai di halaman siswa; fokus pada kontras dan keterbacaan.
- Dialog bawaan browser (`alert`, `confirm`) dilarang; semua konfirmasi memakai dialog aplikasi.

### 11.3 Perilaku penting

- **Pembaruan versi:** Service Worker mendeteksi versi baru dan menampilkan prompt *Versi baru tersedia – Muat ulang* di halaman staf. Di halaman ujian, pembaruan ditunda sampai siswa selesai, agar ujian tidak terganggu. Pengguna tidak perlu lagi menekan Ctrl+Shift+R.
- **Enter di kotak pencarian** dropdown tidak mengirim form (v1.6.0).
- **Cetak:** shell cetak khusus dengan pratinjau seukuran kertas dan CSS `@page`.
- **Status kosong, memuat, dan galat** didefinisikan untuk setiap tabel dan panel monitoring.

### 11.4 Aksesibilitas dan bahasa

- Target WCAG 2.2 AA untuk halaman staf dan halaman ujian: navigasi keyboard, fokus terlihat, label ARIA, kontras.
- Zoom soal (STU-08) bekerja sebagai pengganti zoom browser yang dimatikan Safe Exam Browser.
- Bahasa: Indonesia (bawaan) dan Inggris; Norwegia dihapus, dan pengguna yang memilihnya di v1.x dialihkan ke Indonesia; teks memakai i18next dengan format ICU (dukungan i18next-icu sudah ada di TailAdmin 2.5).

## 12. Migrasi dari v1.6 (Go)

Setiap database sekolah v1.6 dipindah menjadi satu tenant v2.0 lewat alat ETL Rust (`migrator`), satu sekolah per jadwal, di luar jendela ujian, dengan v1.6 tetap hidup sampai rekonsiliasi lulus.

**Langkah per sekolah**

1. **Prasyarat:** database v1.6 sudah menjalankan semua SQL sampai `update_production_2026-11-27.sql`; tidak ada ujian berstatus berlangsung.
2. **Buat tenant** lewat konsol platform (profil, zona waktu, jenjang, tahun ajaran).
3. **Dry-run ETL** ke lingkungan staging: baca database v1.6 (read-only), tulis ke tenant v2.0, hasilkan laporan rekonsiliasi.
4. **Rekonsiliasi:** jumlah siswa, kelas, paket, soal, ujian, peserta, jawaban sama; nilai akhir dihitung ulang di v2.0 sama persis dengan nilai v1.6 untuk semua peserta selesai.
5. **Salin file** dari folder `/uploads` ke object storage dengan prefix tenant; tautan media di konten soal dan wacana (`/uploads/…` dan `/api/uploads/…`) ditulis ulang ke kunci baru.
6. **Cut-over:** bekukan v1.6 (mode baca-saja), jalankan ETL final, arahkan domain sekolah ke v2.0 (atau aktifkan subdomain baru), lalu uji login sampel.
7. **Masa paralel:** v1.6 dipertahankan baca-saja selama 30 hari untuk rujukan, lalu diarsipkan.

**Pemetaan khusus**

| Data v1.6 | Perlakuan di v2.0 |
| --- | --- |
| UUID semua entitas | Dipertahankan apa adanya, ditambah `tenant_id` |
| Password hash bcrypt | Diterima saat login, lalu di-rehash ke argon2id |
| `plain_password` | Dienkripsi saat ETL (kunci per tenant) ke kolom card\_password\_enc; nilai teks biasa tidak disimpan di v2.0 |
| Sesi dan ruang (teks bebas di data siswa) | Dibuat menjadi entitas `exam_session_slots` dan `rooms`, nilai unik per sekolah |
| Tahun Pelajaran / Tahun Ajaran (teks) | Menjadi entitas `academic_years`; yang terbaru ditandai aktif |
| Jawaban PG berupa label ("A") dari klien lama | Dikonversi ke ID opsi sesuai urutan yang dilihat peserta |
| Ujian agama lama tanpa `religion_filter` | Tetap *Semua agama*, ditandai di laporan migrasi untuk ditinjau sekolah |
| Matriks hak akses per sekolah | Role v1.x dipetakan ke peran v2.0 sesuai bagian 3.9; perubahan matriks per sekolah dipetakan ke izin, kunci yang tidak dikenal dilaporkan |
| Pengaturan AI (API key) | Dipindah terenkripsi; sakelar AI dimatikan sampai admin mengonfirmasi |

**Rollback:** sampai langkah 6 selesai diuji, cukup mengembalikan DNS ke v1.6 dan membuka mode tulis. Setelah sekolah menjalankan ujian di v2.0, rollback berarti ekspor tenant dan tidak dijalankan kecuali insiden besar.

## 13. Roadmap rilis bertahap

Pengembangan dibagi lima fase berurutan dengan gerbang mutu di akhir setiap fase; paritas v1.6 dikejar sebelum fitur baru P1.

&#91;embedded content: roadmap v2.0 · 5 fase, 5 gerbang\]

Kebutuhan P1 dikerjakan setelah GA dalam rilis bulanan (v2.1, v2.2, …). Musim ujian sekolah (PTS, PAS/PAT) menjadi batas jadwal pilot: pilot sebaiknya berjalan pada ujian berskala kecil terlebih dahulu, bukan langsung pada ujian akhir semester.

## 14. Risiko, asumsi, dan keputusan terbuka

Risiko terbesar v2.0 adalah kebocoran data antar-sekolah dan regresi perilaku halus yang sudah diperbaiki di v1.x; keduanya ditangani dengan tes otomatis sejak Fase 0, bukan di akhir. Keputusan memakai server sendiri menambah risiko ketiga: gangguan listrik, jaringan, atau perangkat keras di satu lokasi saat ujian berlangsung; mitigasinya ada di 10.4.

| Risiko | Dampak | Mitigasi |
| --- | --- | --- |
| Konteks RLS salah (misalnya `SET LOCAL` di luar transaksi atau koneksi pool yang membawa konteks lama) | Data sekolah lain terbaca | `FORCE ROW LEVEL SECURITY`, newtype `TenantId`, uji isolasi per endpoint di CI, uji khusus PgBouncer |
| Ujian serentak banyak sekolah di jam yang sama | Latensi naik saat puncak | Kalender kapasitas, uji beban sebelum musim ujian, rate limit per tenant, skala node API |
| Regresi perilaku v1.x (puluhan perbaikan di changelog) | Paritas gagal, kepercayaan sekolah turun | Setiap entri *Fixed* di CHANGELOG v1.x menjadi kasus uji; UAT pilot memakai checklist bagian 6 |
| Pesan pub/sub hilang | Pengawas tidak melihat event | `seq` per kanal + snapshot REST; state penting selalu dari PostgreSQL |
| TailAdmin dan shadcn/ui berkembang ke arah berbeda | UI tidak konsisten, upgrade sulit | Keduanya di atas Base UI; TailAdmin hanya untuk kerangka; token bersama; upgrade TailAdmin dijadwalkan per kuartal |
| Kesalahan migrasi data | Nilai siswa berubah, sengketa nilai | Rekonsiliasi nilai ulang 100% peserta sebelum cut-over |
| Biaya AI melonjak | Tagihan tak terduga | Kuota per tenant, sakelar AI, opsi kunci milik sekolah |
| Kapasitas tim Rust | Jadwal mundur | Fase bertahap, paritas diprioritaskan sebelum fitur baru, spesifikasi diambil langsung dari perilaku v1.6 |
| Kebijakan akses salah konfigurasi | Pengawas terkunci saat ujian berjalan, atau akses terlalu luas | Mode shadow sebelum enforce, simulasi keputusan, tenant hanya memakai template teruji, kardinalitas menjamin selalu ada Admin Sekolah dengan access:manage |

**Asumsi**

- "Auntum" pada permintaan berarti **Axum**.
- "Tailadmin v.2.5" berarti TailAdmin React lini 2.5 (2.5.0 rilis 28 Okt 2026, 2.5.1 rilis 17 Nov 2026).
- Siswa tetap mengakses lewat browser/PWA dan Safe Exam Browser/Exambro, bukan aplikasi native.
- Perilaku v1.6 yang tercatat di CHANGELOG dan RELEASENOTES adalah spesifikasi acuan, kecuali disebut berubah di dokumen ini.

**Keputusan yang sudah diambil (28 Nov 2026)**

| Topik | Keputusan | Diterapkan di |
| --- | --- | --- |
| Nama produk dan domain | Ezyverse CBT (diganti dari Go CBT pada 1 Des 2026); goschool.id sebagai domain utama untuk pendaftaran; subdomain tenant di bawah goschool.id atau ezyverse.id | 1, 4.3 |
| Definisi tenant | Sekolah (satuan pendidikan ber-NPSN); yayasan sebagai organisasi di atasnya | 4.1 |
| Database dedicated | Tersedia sejak GA untuk paket Enterprise | 4.2, 4.5 |
| Password Kartu Login | Disimpan terenkripsi (kunci per tenant), hanya dapat dibuka Admin dan Operator, setiap pembukaan diaudit | AUTH-10, 8, 10.2, 12 |
| Hosting dan object storage | Server sendiri di Indonesia; object storage S3-compatible swakelola | 5.1, 10.3, 10.4 |
| Model harga | Per siswa aktif per tahun ajaran | 4.5, PLT-10 |
| Definisi siswa aktif | Jumlah tertinggi siswa berstatus aktif selama tahun ajaran | 4.5 |
| Kunci AI | Keduanya: kuota platform bawaan, sekolah boleh memasang kunci sendiri | 4.5, SET-03 |
| Parser DOCX | Tetap di frontend; server memvalidasi ulang hasil parse | 5.1, QB-08, 9 |
| Pendaftaran mandiri | Tersedia saat GA, tenant baru mulai sebagai trial | 4.4, PLT-02 |
| Verifikasi pendaftaran | Cukup NPSN unik + verifikasi email, tanpa persetujuan Super Admin | 4.4 |
| Bahasa | Indonesia dan Inggris; Norwegia dihapus | STU-14, 11.4 |
| Model kontrol akses | Symmetric RBAC (NIST level 4, mencakup RBAC3) + ABAC kontekstual bertahap, Tahap A–D (30 Nov 2026) | 3, 5.1, 8, 9, 12, 14 |
| Integrasi dengan SIM Sekolah | Registri tenant dan akun terpisah; jalur SSO disiapkan (NPSN sebagai kunci pemetaan, port penyedia identitas) (30 Nov 2026) | 4.3 |

Tidak ada keputusan yang masih terbuka per 28 Nov 2026.

Catatan: keputusan hosting berubah dari cloud/colocation menjadi server sendiri; bagian 5.1, 10.3, 10.4, dan pembuka bagian 14 sudah disesuaikan.
