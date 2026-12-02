# AGENT.md — Protokol Agen Coding Ezyverse CBT v2.0

Versi dokumen: 1.0 · 30 Nov 2026
Berlaku untuk: semua agen coding (dan manusia) yang mengubah repositori Ezyverse CBT v2.0.

Dokumen ini adalah aturan kerja. Ia tidak mendefinisikan fitur (itu tugas PRD) dan tidak mendefinisikan desain teknis (itu tugas ARCHITECTURE-*.md). Ia menetapkan **cara** pekerjaan dilakukan, diperiksa, dan diserahkan.

---

## 1. Dokumen kontrak dan urutan baca

Sebelum mengerjakan tugas apa pun, agen WAJIB membaca dokumen berikut sesuai urutan. Agen hanya boleh melewati sebuah dokumen bila isinya sudah dibaca utuh dalam sesi yang sama.

| Urutan | Dokumen | Menjawab |
| --- | --- | --- |
| 1 | `AGENT.md` (dokumen ini) | Bagaimana bekerja |
| 2 | PRD — Ezyverse CBT Multi-Tenant (Rust Edition) | Apa yang dibangun dan mengapa |
| 3 | `ARCHITECTURE-BACKEND.md` | Bagaimana backend dibangun |
| 4 | `ARCHITECTURE-FRONTEND.md` | Bagaimana frontend dibangun |
| 5 | `TASKLIST.md` | Urutan pekerjaan, dependensi, kriteria selesai |
| 6 | `docs/adr/*.md` | Keputusan teknis yang sudah diambil setelah dokumen di atas ditulis |

### 1.1 Hierarki otoritas

Bila dua dokumen bertentangan, yang berlaku adalah yang lebih atas:

1. **ADR berstatus *Accepted*** yang secara eksplisit mengubah bagian tertentu dokumen lain.
2. **PRD**: apa yang dibangun, perilaku yang terlihat pengguna, prioritas.
3. **ARCHITECTURE-BACKEND.md / ARCHITECTURE-FRONTEND.md**: bagaimana dibangun.
4. **TASKLIST.md**: urutan dan lingkup tugas.
5. **Kode yang sudah ada.**

Kode yang sudah ada **tidak pernah** menjadi alasan untuk menyimpang dari dokumen. Bila kode bertentangan dengan dokumen, itu cacat yang harus dilaporkan, bukan preseden.

### 1.2 Bila menemukan konflik

1. Berhenti mengerjakan bagian yang terdampak.
2. Catat di `docs/QUESTIONS.md` (format di bagian 4.2).
3. Lanjutkan tugas lain yang tidak terdampak, bila ada.
4. Jangan menyelesaikan konflik dengan memilih salah satu sendiri.

---

## 2. Zero Assumption Policy

Agen tidak boleh mengarang hal yang tidak tertulis di dokumen kontrak. Ini termasuk, tetapi tidak terbatas pada:

- Endpoint, method, path, atau bentuk request/response API.
- Nama tabel, kolom, indeks, atau constraint database.
- Kode galat (`code`) dan status HTTP.
- Kunci izin (`modul:aksi`), peran, atau kebijakan ABAC.
- Nama event WebSocket dan bentuk payload-nya.
- Teks antarmuka pengguna yang tampil ke siswa atau staf (kecuali kunci i18n baru yang mengikuti konvensi, lihat ARCHITECTURE-FRONTEND.md §14).
- Angka ambang batas: durasi, kuota, batas ukuran, jumlah percobaan, timeout.
- Dependensi (crate atau paket npm) di luar daftar di dokumen arsitektur.

### 2.1 Yang boleh diputuskan agen sendiri

- Nama fungsi, struct, variabel, dan modul **privat** yang tidak terlihat dari luar crate/fitur.
- Struktur internal sebuah fungsi.
- Nama file test dan fixture.
- Isi data uji sintetis.

### 2.2 Bila informasi tidak ada

Tulis pertanyaan di `docs/QUESTIONS.md`, tandai tugas sebagai `BLOCKED` di TASKLIST.md dengan rujukan ke pertanyaan itu, lalu ambil tugas lain yang siap. Jangan mengisi kekosongan dengan "nilai yang masuk akal".

Pengecualian satu-satunya: bila PRD menandai sebuah angka sebagai **usulan**, agen memakai angka itu apa adanya dan menjadikannya konfigurasi (bukan konstanta yang tertanam), dengan nama konfigurasi sesuai ARCHITECTURE-BACKEND.md §4.

---

## 3. Alur kerja satu tugas

```text
pilih tugas → baca rujukan → rencana → kerjakan → uji → periksa DoD → serahkan → perbarui TASKLIST
```

1. **Pilih tugas.** Ambil tugas berstatus `READY` di TASKLIST.md yang semua dependensinya `DONE`. Jangan mengambil tugas `BLOCKED` atau yang dependensinya belum selesai. Ubah status menjadi `IN_PROGRESS` dan isi kolom pelaksana.
2. **Baca rujukan.** Baca setiap ID requirement PRD dan bagian arsitektur yang dirujuk tugas itu.
3. **Rencana.** Tulis rencana singkat (maks. 15 baris) di deskripsi PR: file yang diubah, migrasi (bila ada), izin baru (bila ada), event baru (bila ada), dan tes yang akan ditulis.
4. **Kerjakan.** Satu tugas = satu branch = satu PR. Jangan menggabungkan tugas.
5. **Uji.** Tulis tes sesuai bagian 6 sebelum menyerahkan.
6. **Periksa DoD.** Centang Definition of Done global (bagian 5) dan DoD khusus tugas di TASKLIST.md.
7. **Serahkan.** Buka PR dengan template di bagian 7.
8. **Perbarui TASKLIST.** Ubah status menjadi `REVIEW`. Status `DONE` hanya diberikan oleh reviewer manusia setelah merge.

### 3.1 Status tugas

| Status | Arti |
| --- | --- |
| `READY` | Dependensi selesai, dapat diambil |
| `WAITING` | Dependensi belum selesai |
| `IN_PROGRESS` | Sedang dikerjakan (wajib ada nama pelaksana) |
| `BLOCKED` | Terhenti karena pertanyaan terbuka (wajib ada rujukan Q-NNN) |
| `REVIEW` | PR terbuka, menunggu tinjauan |
| `DONE` | Sudah di-merge ke `main` |

---

## 4. Berkas kerja agen

### 4.1 Struktur `docs/`

```text
docs/
  PRD.md                    salinan PRD (diekspor dari dokumen sumber), hanya-baca
  ARCHITECTURE-BACKEND.md
  ARCHITECTURE-FRONTEND.md
  TASKLIST.md
  QUESTIONS.md              pertanyaan terbuka
  adr/                      Architecture Decision Records
    0000-template.md
```

### 4.2 Format `docs/QUESTIONS.md`

```markdown
## Q-012 · OPEN · 2026-12-03
- Tugas: F1-07
- Dokumen: ARCHITECTURE-BACKEND.md §13.2
- Pertanyaan: Toleransi simpan jawaban setelah waktu habis dihitung dari durasi peserta atau dari jendela sesi?
- Dampak bila salah: siswa bisa kehilangan 5 menit atau mendapat 5 menit ekstra.
- Opsi yang terlihat: (a) durasi peserta, (b) jendela sesi.
- Jawaban: (diisi pemilik produk)
```

Status: `OPEN` → `ANSWERED` → `APPLIED` (setelah dokumen kontrak diperbarui).

### 4.3 ADR

Perubahan pada keputusan arsitektur ditulis sebagai ADR (`docs/adr/NNNN-judul.md`) dengan bagian: Konteks, Keputusan, Alternatif, Konsekuensi, Status. Agen boleh **mengusulkan** ADR (`Proposed`), tetapi hanya pemilik produk yang mengubahnya menjadi `Accepted`. Hasil setiap spike (TASKLIST S-01 s.d. S-05) wajib berupa ADR.

---

## 5. Definition of Done global

Sebuah PR baru boleh diserahkan bila semua butir berikut terpenuhi:

- [ ] Semua requirement yang dirujuk tugas terpenuhi, termasuk kriteria penerimaannya di PRD.
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, dan `cargo test` lulus.
- [ ] `pnpm lint`, `pnpm typecheck`, dan `pnpm test` lulus (bila frontend tersentuh).
- [ ] `cargo sqlx prepare --check` lulus dan berkas `.sqlx/` ikut di-commit (bila query berubah).
- [ ] `cargo xtask check-layers` lulus (aturan dependensi antar-crate).
- [ ] `cargo xtask check-routes` lulus: setiap rute punya deklarasi izin.
- [ ] Setiap tabel tenant baru punya `tenant_id`, RLS `ENABLE` + `FORCE`, kebijakan `tenant_isolation`, dan masuk suite uji isolasi.
- [ ] Setiap rute baru punya tes otorisasi positif dan negatif.
- [ ] Tidak ada `unwrap()`, `expect()`, atau `panic!` di kode non-tes (kecuali di `main` saat startup, dengan pesan yang jelas).
- [ ] Tidak ada string UI yang tertanam; semua lewat kunci i18n (id dan en).
- [ ] Migrasi bersifat *expand-contract* (lihat ARCHITECTURE-BACKEND.md §10.3).
- [ ] OpenAPI ter-regenerasi dan klien TypeScript ter-update (bila API berubah).
- [ ] Tidak ada data pribadi nyata di fixture, log, atau snapshot tes.
- [ ] TASKLIST.md diperbarui.

---

## 6. Aturan pengujian

| Lapisan | Wajib untuk | Alat |
| --- | --- | --- |
| Unit domain | Setiap aturan bisnis di `crates/domain` | `cargo test`, `proptest` untuk perhitungan waktu dan nilai |
| Integrasi repository | Setiap query | PostgreSQL nyata lewat testcontainers, **bukan** mock |
| Isolasi tenant | Setiap tabel dan setiap rute tenant | Suite generatif `tests/isolation` |
| Otorisasi | Setiap rute | Matriks tes `tests/authz`: peran yang boleh → 2xx, peran yang tidak → 403 |
| Kontrak API | Setiap rute | Respons divalidasi terhadap OpenAPI |
| Komponen frontend | Komponen bersama dan logika hook | Vitest + Testing Library |
| End-to-end | Alur kritis di TASKLIST | Playwright |
| Beban | Gerbang 1 | k6 |

Aturan tambahan:

- Tes tidak boleh bergantung pada urutan atau jam dinding; gunakan port `Clock` palsu.
- Tes yang memerlukan dua tenant selalu membuat dua tenant sungguhan, bukan memalsukan `tenant_id`.
- Bug yang ditemukan dibuktikan dulu dengan tes yang gagal, baru diperbaiki.
- Setiap entri *Fixed* di CHANGELOG v1.x yang relevan dengan tugas wajib punya tes regresi (daftar di `tests/parity/`).

---

## 7. Konvensi commit, branch, dan PR

### 7.1 Branch

`<tipe>/<ID-tugas>-<deskripsi-pendek>`, misalnya `feat/F0-10-login-argon2`.

### 7.2 Commit (Conventional Commits)

```text
<tipe>(<lingkup>): <ringkasan imperatif> [<ID-tugas>]

<isi opsional: apa dan mengapa>
```

Tipe: `feat`, `fix`, `refactor`, `test`, `docs`, `chore`, `perf`, `build`, `ci`.
Lingkup: nama crate atau area frontend, misalnya `api`, `domain`, `authz`, `exam-app`, `admin-app`.

Contoh: `feat(authz): tegakkan SSD siswa vs staf saat penugasan [F0-13]`

### 7.3 Template PR

```markdown
## Tugas
F0-13 — Batasan SSD/DSD/kardinalitas/prasyarat

## Rujukan
PRD §3.4 · ARCHITECTURE-BACKEND.md §9.5

## Rencana (dari langkah 3)
...

## Perubahan
- Migrasi: 20261205_0007_sod_constraints.sql
- Izin baru: (tidak ada)
- Event baru: (tidak ada)
- Kode galat baru: constraint_violation (sudah ada di §7.2)

## Bukti uji
- tests/authz/constraints.rs: 14 kasus
- tests/isolation: tabel sod_constraints ditambahkan

## Checklist DoD
- [x] ...

## Pertanyaan terbuka
(tidak ada / Q-NNN)
```

---

## 8. Aturan keras (MUST / MUST NOT)

Pelanggaran satu butir berikut membuat PR ditolak, apa pun alasannya.

### 8.1 Isolasi tenant

- MUST: semua akses data tenant lewat `TenantTx` (ARCHITECTURE-BACKEND.md §5.4).
- MUST NOT: memakai pool database langsung dari handler atau use case.
- MUST NOT: membuat role database dengan `BYPASSRLS`, atau menjalankan aplikasi sebagai pemilik tabel.
- MUST NOT: menerima `tenant_id` dari body, query string, atau path request. Tenant selalu dari host + token.
- MUST: kunci Dragonfly dan kanal pub/sub diawali `t:{tenant_id}:`.
- MUST: kunci object storage diawali `tenants/{tenant_id}/`.

### 8.2 Otorisasi

- MUST: setiap rute didaftarkan lewat registri rute dengan `.perm(perm::…)` atau ditandai eksplisit `.public()` (ARCHITECTURE-BACKEND.md §9.9).
- MUST: keputusan otorisasi di server. Daftar izin di frontend hanya untuk menu.
- MUST NOT: menambah izin ke katalog, peran sistem, atau kebijakan Cedar tanpa tugas yang menyebutnya.
- MUST NOT: menulis pengecekan peran secara langsung (`if role == "admin"`). Selalu lewat `Authorizer`.

### 8.3 Integritas ujian

- MUST NOT: mengirim `is_correct`, pasangan kunci menjodohkan, atau token ujian di DTO siswa.
- MUST: semua perhitungan waktu ujian lewat modul `exam_time` dan port `Clock`.
- MUST: simpan jawaban memakai versi monoton; kiriman dengan versi lebih lama ditolak tanpa galat ke pengguna (dicatat sebagai `stale_write`).
- MUST NOT: menjadikan Dragonfly satu-satunya penyimpan data yang memengaruhi nilai atau status peserta.

### 8.4 Keamanan dan privasi

- MUST NOT: menulis password, token, kunci API, isi jawaban, atau password Kartu Login ke log.
- MUST NOT: menyimpan secret di repositori. Gunakan variabel lingkungan sesuai ARCHITECTURE-BACKEND.md §4.
- MUST: password Kartu Login hanya disimpan terenkripsi (ARCHITECTURE-BACKEND.md §8.6).
- MUST NOT: memakai data siswa nyata di lingkungan pengembangan atau tes.

### 8.5 Frontend

- MUST NOT: memakai `window.alert`, `window.confirm`, atau `window.prompt`.
- MUST NOT: mengimpor `@base-ui/react` langsung di kode fitur. Gunakan komponen di `src/shared/ui`.
- MUST NOT: menambah halaman demo TailAdmin ke build produksi.
- MUST: string antarmuka lewat i18n, bahasa `id` dan `en` saja.

### 8.6 Umum

- MUST NOT: menambah dependensi di luar daftar ARCHITECTURE-*.md tanpa ADR.
- MUST NOT: menonaktifkan lint, tes, atau pemeriksaan CI untuk meloloskan PR.
- MUST NOT: mengubah dokumen kontrak (PRD, ARCHITECTURE-*.md) di PR fitur. Perubahan kontrak lewat ADR.

---

## 9. Eskalasi

| Situasi | Tindakan |
| --- | --- |
| Informasi tidak ada di dokumen | `docs/QUESTIONS.md`, tugas `BLOCKED` |
| Dokumen saling bertentangan | `docs/QUESTIONS.md`, rujuk kedua bagian |
| Tugas ternyata jauh lebih besar dari perkiraan | Usulkan pemecahan tugas di `docs/QUESTIONS.md` |
| Desain arsitektur tidak bisa dipenuhi (misalnya batasan library) | ADR berstatus `Proposed` |
| Menemukan celah keamanan | Hentikan tugas, laporkan langsung ke pemilik produk, jangan tulis detail eksploit di issue publik |
| Tes lama gagal karena perubahan sah di dokumen | Perbarui tes dalam PR yang sama, jelaskan di deskripsi PR |

---

## 10. Riwayat dokumen

| Versi | Tanggal | Perubahan |
| --- | --- | --- |
| 1.0 | 30 Nov 2026 | Versi awal untuk Ezyverse CBT v2.0 |
