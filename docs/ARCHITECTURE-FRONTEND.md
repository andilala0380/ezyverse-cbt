# ARCHITECTURE-FRONTEND.md — Ezyverse CBT v2.0

Versi dokumen: 1.0 · 30 Nov 2026
Status: kontrak arsitektur frontend. Perubahan hanya lewat ADR (AGENT.md §4.3).
Rujukan utama: PRD — Ezyverse CBT Multi-Tenant (Rust Edition), bagian 6, 7, 11; ARCHITECTURE-BACKEND.md.

---

## 1. Ringkasan dan prinsip

Frontend Ezyverse CBT adalah **satu aplikasi React (Vite)** yang dilayani di semua host tenant, dengan tiga area yang dipecah per route agar siswa hanya mengunduh kode halaman ujian.

1. **Server memutuskan, klien menampilkan.** Izin di klien hanya untuk menyembunyikan menu; setiap aksi tetap diperiksa server.
2. **Halaman ujian siswa adalah prioritas tertinggi**: ringan, tahan putus koneksi, tidak pernah kehilangan jawaban.
3. **Satu sumber komponen**: komponen interaktif dari `src/shared/ui` (shadcn/ui flavor Base UI); TailAdmin hanya untuk kerangka halaman dan grafik.
4. **Tanpa dialog bawaan browser**, tanpa string UI tertanam.
5. **Kontrak dari backend**: tipe API dan event dihasilkan dari `openapi.json` dan `events.schema.json`, tidak ditulis tangan.

---

## 2. Stack dan versi

| Kebutuhan | Pilihan | Catatan |
| --- | --- | --- |
| UI library | React 19.3 | Rilis 9 Sep 2026 |
| Build | Vite (versi stabil terbaru saat F0-01), TypeScript `strict` + `noUncheckedIndexedAccess` | |
| Styling | Tailwind CSS v4 | Token di `@theme` (§6) |
| Komponen | shadcn/ui, flavor **Base UI** (style `base-*`) | Default shadcn sejak Juli 2026 |
| Template admin | TailAdmin React 2.5.1 | 2.5.0 memakai `@base-ui/react`, TanStack Table v9, react-hook-form + zod, i18next-icu |
| Routing | React Router (versi yang dipakai TailAdmin 2.5.1) | |
| Server state | TanStack Query | |
| Client state | Zustand | Hanya state UI dan sesi di memori |
| Form | react-hook-form + zod | Sudah dibawa TailAdmin 2.5 |
| Tabel | TanStack Table v9 | Sudah dibawa TailAdmin 2.5 |
| i18n | i18next + i18next-icu | Bahasa `id` (bawaan) dan `en` |
| Offline | Dexie (IndexedDB), Cache API | Halaman ujian |
| PWA | vite-plugin-pwa (Workbox) | §12 |
| Konten | KaTeX, renderer Markdown internal (porting v1.x) | |
| DOCX | JSZip + `DOMParser` (import, porting parser v1.x), `docx` (export, dimuat terpisah) | §18 |
| Grafik | ApexCharts (bawaan TailAdmin) | Halaman analitik |
| Klien API | `openapi-typescript` + `openapi-fetch` | Tipe dihasilkan dari backend |
| Uji | Vitest, Testing Library, Playwright, `@axe-core/playwright` | |

Paket di luar tabel ini memerlukan ADR.

---

## 3. Struktur proyek

```text
frontend/
  index.html
  vite.config.ts
  src/
    main.tsx
    app/
      router.tsx            definisi route tiga area + guard
      providers.tsx         QueryClient, i18n, tema, toast
      guards/               RequireAuth, RequirePermission, RequireArea
    areas/
      exam/                 /exam — siswa
      admin/                /admin — staf sekolah
      platform/             /platform — tim platform
      public/               /login, /daftar (pendaftaran di goschool.id)
    features/               satu folder per modul domain
      students/ classes/ question-bank/ exams/ monitoring/ results/
      administration/ violations/ settings/ access-control/ tenants/ signup/
      <fitur>/
        api.ts              pemanggil API (memakai klien hasil generate)
        queries.ts          query key + hook TanStack Query
        schema.ts           skema zod form
        components/
        pages/
    shared/
      ui/                   komponen shadcn/ui (Base UI) + komposit (§16)
      lib/
        api-client.ts       instance openapi-fetch + interceptor
        ws-client.ts        §10
        authz.ts            useCan, CanRender (§9)
        offline/            antrean jawaban Dexie (§11.3)
        zoom/               useQuestionZoom (§11.6)
        anticheat/          §11.5
        print/              shell cetak (§13)
        markdown/           renderer + KaTeX + media
        tenant-theme.ts
      i18n/
        id/  en/            namespace JSON per fitur
      types/
        api.d.ts            hasil openapi-typescript (jangan diedit)
        events.d.ts         hasil dari events.schema.json (jangan diedit)
    layouts/
      tailadmin/            shell TailAdmin: Sidebar, Header, PageContainer
      exam/                 shell ringan halaman ujian
      print/                shell cetak
    styles/
      tokens.css            §6
      tailadmin.css         gaya TailAdmin yang dipakai (tanpa demo)
```

Alias path: `@/app`, `@/features`, `@/shared`, `@/layouts`, `@/areas`.
Fitur tidak boleh mengimpor fitur lain secara langsung; yang dipakai bersama dipindah ke `shared`.

---

## 4. Area, routing, dan anggaran bundle

| Area | Host | Shell | Guard | Anggaran JS awal (gzip) |
| --- | --- | --- | --- | --- |
| `/exam` | Host tenant | `layouts/exam` | Peran Siswa | **< 250 KB** (PRD 10.1) |
| `/admin` | Host tenant | `layouts/tailadmin` | Peran staf | < 450 KB; halaman berat di-lazy |
| `/platform` | `PLATFORM_CONSOLE_HOST` **[Q-002]** | `layouts/tailadmin` | Pengguna platform | Tidak dibatasi ketat |
| `/login` | Host tenant | Minimal | Publik | Berbagi chunk dengan `/exam` |
| `/daftar` | `goschool.id` | Minimal | Publik | Terpisah |

- Setiap area di-load dengan `React.lazy`. `vite.config.ts` mengatur `manualChunks` agar TailAdmin, ApexCharts, `docx`, JSZip, dan TanStack Table tidak masuk chunk `/exam`.
- CI menjalankan `pnpm build && pnpm size-check`; anggaran terlampaui = gagal.
- Area `/platform` hanya didaftarkan di router bila `window.location.host` = host konsol platform yang dikirim backend lewat `GET /api/v1/bootstrap` (bukan ditanam di kode).

`GET /api/v1/bootstrap` (publik, per host) mengembalikan: jenis host (`tenant` | `platform` | `signup`), nama dan logo tenant, bahasa bawaan, warna aksen, dan versi build backend.

---

## 5. Integrasi TailAdmin 2.5 dan shadcn/ui

Keduanya berbasis Base UI, jadi hanya ada satu pustaka primitif. Pembagian tanggung jawab:

| Dari TailAdmin | Dari shadcn/ui (`src/shared/ui`) |
| --- | --- |
| Sidebar, Header, layout halaman, breadcrumb | Button, Input, Select, Combobox, Dialog, Sheet, Popover, Tooltip, Tabs, Checkbox, Switch, Toast, DropdownMenu, Table primitives |
| Kartu statistik dashboard, grafik ApexCharts | Semua komponen form dan interaksi |
| Halaman kosong/galat bergaya TailAdmin (disesuaikan) | Komponen komposit Ezyverse CBT (§16) |

Aturan:

1. Saat F0-23, salin hanya bagian TailAdmin 2.5.1 yang dipakai ke `layouts/tailadmin` dan `styles/tailadmin.css`. Halaman demo (e-commerce, logistik, HR, dll.) **tidak** masuk repositori.
2. Komponen form TailAdmin yang tumpang tindih dengan shadcn/ui tidak dipakai; formulir selalu memakai `shared/ui`.
3. Kode di `features/` dan `areas/` **dilarang** mengimpor `@base-ui/react` langsung (ESLint `no-restricted-imports`).
4. Pembaruan TailAdmin dijadwalkan per kuartal (PRD 14) dan dikerjakan sebagai tugas tersendiri dengan diff yang ditinjau.

---

## 6. Token desain dan tema

- `src/styles/tokens.css` mendefinisikan variabel di blok `@theme` Tailwind v4: warna (latar, permukaan, teks, aksen, status: sukses/peringatan/kritis), radius, spasi, tipografi.
- TailAdmin dan shadcn/ui membaca variabel yang sama; tidak ada warna hex di komponen.
- Tema gelap lewat kelas `dark` pada `<html>`; preferensi disimpan per pengguna.
- Warna aksen per tenant (PRD SET-07, P1) disuntikkan dari `bootstrap` sebagai override variabel `--color-accent-*`; kontras diperiksa terhadap WCAG AA sebelum diterapkan, bila gagal pakai aksen bawaan.
- Halaman siswa tidak memakai efek blur, glow, atau gradien dekoratif (arah v1.1.1).

---

## 7. Data dan klien API

### 7.1 Klien

- `pnpm gen:api` menjalankan `openapi-typescript` atas `openapi.json` dari backend → `src/shared/types/api.d.ts`. CI gagal bila berkas hasil generate berbeda dari yang di-commit.
- `api-client.ts` membungkus `openapi-fetch` dengan interceptor:
  - menyisipkan `Authorization: Bearer <access>` dan `Accept-Language`;
  - pada 401 `token_expired`, menjalankan refresh **sekali** (single-flight) lalu mengulang request;
  - pada galat, mengubah amplop `{code, message, details}` menjadi `ApiError` bertipe; komponen menampilkan `message` dari server atau kunci i18n `errors.<code>` bila ada;
  - menambahkan `Idempotency-Key` (UUID acak) pada request yang ditandai di OpenAPI sebagai idempoten.

### 7.2 TanStack Query

- Kunci query: `[fitur, entitas, params]`, misalnya `['exams', 'participants', { examId, status }]`. Definisi kunci hanya di `features/<fitur>/queries.ts`.
- Event realtime memperbarui cache lewat `queryClient.setQueryData` atau `invalidateQueries` (§10.4), bukan polling, kecuali mode cadangan.
- `staleTime` bawaan 30 detik untuk data master; 0 untuk Live Monitoring (diperbarui event).

### 7.3 Pagination dan tabel

- Backend memakai cursor (PRD 9). Komponen `DataTable` (§16) mendukung mode cursor dan mode *Semua* untuk tabel kecil.
- Pilihan jumlah baris 10/25/50/100/Semua (PRD MST-10).

---

## 8. Autentikasi di klien

- Access token disimpan **hanya di memori** (Zustand tanpa persist). Refresh token ada di cookie `HttpOnly` yang tidak bisa dibaca JavaScript.
- Saat aplikasi dimuat, klien memanggil `POST /api/v1/auth/refresh` untuk mendapat access token; gagal → ke `/login`.
- `device_id`: string acak 128-bit di `localStorage` kunci `gocbt_device_id` (sengaja tetap memakai prefix lama dari v1.x, satu-satunya pengecualian prefix `ezcbt`, agar perangkat siswa dari v1.6 tetap dikenali setelah migrasi). `device_label`: hasil parsing user agent, misalnya "Chrome · Android".
- "Ingat saya" hanya menyimpan username (PRD AUTH-11).
- Halaman login menangani kode galat perangkat dengan modal:
  - `account_in_use` → `ResetLoginModal` (tombol *Ajukan Reset Login*).
  - `device_approval_pending` / `login_reset_pending` → `ApprovalWaitingModal`: penghitung waktu tunggu, coba ulang tiap 5 detik dengan `auto_retry: true`, hanya tertutup lewat *Batalkan*.
  - `device_request_rejected` → modal tertutup, alasan ditampilkan.
  - `login_reset_unavailable` → pesan untuk menghubungi pengawas.
- Pesan `force_logout` / `kick` dari WebSocket: keluar layar penuh, lepas wake lock, kirim antrean jawaban tertunda (maks. 3 detik), tampilkan dialog penjelasan, lalu ke `/login`.

---

## 9. Otorisasi di UI

- `GET /api/v1/auth/me` mengembalikan profil, peran aktif, dan **izin efektif** (kunci + cakupan ringkas).
- `useCan(permission, scope?)` dan `<CanRender perm="…">` dipakai untuk menu, tombol, dan kolom aksi. Tidak ada pengecekan nama peran di komponen.
- Pengalih *Bertindak sebagai* di header (PRD 3.3) tampil bila user punya lebih dari satu kombinasi peran yang dibatasi DSD; mengganti peran memanggil `PUT /auth/session/roles`, lalu memuat ulang `me` dan membuang cache query.
- Event `authz_changed` → muat ulang `me`, invalidasi semua query, tutup dialog yang aksinya tidak lagi diizinkan dengan pesan.
- Respons 403 dari server selalu ditampilkan dengan pesan dari server, walaupun tombolnya terlihat (menu bisa usang).
- Halaman **Kontrol Akses** (`features/access-control`): tab Peran, Penugasan, Batasan, Kebijakan, Tinjauan Akses, Simulasi (PRD 3.7). Tab Tinjauan dan Simulasi juga untuk izin `access:review`.

---

## 10. Klien realtime

### 10.1 Koneksi

1. `POST /api/v1/ws/ticket` → tiket.
2. `new WebSocket('wss://<host>/ws?ticket=…')`.
3. Heartbeat `ping` tiap 15 detik (sekaligus presence).
4. Putus → reconnect dengan backoff eksponensial + jitter (1, 2, 4, 8, 16, maks. 30 detik). `reconnect_hint` dari server → reconnect dengan jeda acak 0–10 detik.
5. Kode tutup 4008 (antrean penuh) → reconnect lalu snapshot.

### 10.2 Langganan

- Staf membuka Live Monitoring → kirim `subscribe` ke `exam:{id}:staff`; keluar halaman → `unsubscribe`.
- Kanal pribadi, staf, dan siswa diikuti otomatis oleh server (ARCHITECTURE-BACKEND.md §11.3).

### 10.3 Urutan dan celah

- Klien menyimpan `seq` terakhir per topik. `seq` melompat → panggil endpoint snapshot topik itu (misalnya `GET /admin/exams/{id}/participants`) lalu lanjutkan.
- Setelah reconnect, selalu ambil snapshot untuk topik yang sedang dibuka.

### 10.4 Pemetaan event ke UI

| Event | Efek di klien |
| --- | --- |
| `participant_progress`, `progress_batch`, `participant_status` | `setQueryData` daftar peserta |
| `violation` | Kartu di `ViolationToastStack`, entri lonceng, update baris peserta |
| `device_event` | `DeviceNoticeCard`, panel *Siswa Login di Perangkat Lain* |
| `system_notice` | `SystemNoticeCard`, lonceng |
| `time_extension` | Siswa: perbarui tenggat tanpa reload |
| `proctor_warning` | Siswa: `ProctorWarningModal` + bunyi, `ack` saat *Saya Mengerti* |
| `force_submitted`, `kick`, `force_logout` | Siswa: alur §8 |
| `unblocked`, `reopened` | Siswa: lanjutkan ujian |
| `authz_changed` | §9 |
| `maintenance_notice` | Banner di halaman staf |

Saat WebSocket tidak tersedia > 30 detik, halaman staf beralih ke polling 10 detik dan menampilkan indikator *Realtime terputus* (PRD 7.4).

---

## 11. Aplikasi ujian siswa

### 11.1 Alur

`/exam` (daftar ujian, tab Akan Datang/Tersedia bawaan) → konfirmasi + token → layar penuh + peringatan tata tertib → halaman pengerjaan → konfirmasi selesai → halaman hasil (nilai hanya bila diizinkan server).

### 11.2 Waktu

- Setiap respons `/state` dan `/paper` membawa `server_now`. Klien menghitung `offset = server_now − Date.now()` dan memakai `now() + offset` untuk timer.
- Tenggat berasal dari server (`deadline`) dan diperbarui oleh `time_extension`. Jam perangkat yang diubah tidak memengaruhi sisa waktu (PRD kriteria STU).
- Timer mencapai nol → kirim antrean jawaban, lalu `submit`; bila offline, submit masuk antrean (PRD 10.5).

### 11.3 Antrean jawaban offline (Dexie)

Database per pengguna: `ezcbt-exam-<tenantId>-<userId>`.

| Tabel | Kunci | Kolom |
| --- | --- | --- |
| `papers` | `participantId` | paper JSON (tanpa kunci jawaban), `fetchedAt` |
| `answers` | `[participantId+questionId]` | `value`, `version`, `status` (`pending` \| `synced`), `updatedAt` |
| `outbox` | `clientEventId` | jenis (`violation` \| `indicator` \| `submit` \| `warning_ack`), payload, `createdAt` |

Aturan:

- Setiap perubahan jawaban: `version = max(versi_server_terakhir, versi_lokal) + 1`, simpan `pending` di Dexie **sebelum** mengirim.
- Pengiriman lewat **antrean serial per soal**: jawaban baru untuk soal yang sama menunggu kiriman sebelumnya selesai (PRD STU-05).
- Pemicu kirim ulang: event `online`, `visibilitychange` ke visible, interval 10 detik, tombol *Kirim sekarang* (PRD STU-06). Kirim ulang massal memakai `POST …/answers/sync` (maks. 200 per request).
- Respons `applied: false` (`stale_write`) → tandai `synced` (server sudah punya versi lebih baru).
- Pita *"N jawaban belum tersimpan"* tampil bila ada `pending` lebih lama dari 10 detik.
- Database dihapus setelah submit dikonfirmasi server.

### 11.4 Media dan prefetch

- Paper berisi URL media bertanda tangan (ARCHITECTURE-BACKEND.md §14) yang dapat dipakai langsung di `<img>`, `<audio>`, `<video>`.
- Saat ujian dimulai, semua gambar di paper diunduh ke Cache API `ezcbt-media-<participantId>` (pencocokan `ignoreSearch`), agar tetap tampil saat offline (PRD STU-07). Audio/video tidak di-prefetch penuh.
- Audio/video diberi `key` per soal + URL dan dijeda saat pindah soal (PRD STU-09).

### 11.5 Anti-cheat dan indikasi fokus

Modul `shared/lib/anticheat`:

- Masuk layar penuh saat mulai; `fullscreenchange` keluar → pelanggaran `fullscreen_exit` + modal peringatan dengan tombol *Kembali* yang memanggil `requestFullscreen()`.
- `visibilitychange` (hidden) dan `blur` jendela → pelanggaran sesuai jenis.
- Indikasi fokus (PRD AC-04): deteksi API fokus yang dipalsukan (`document.hidden`, `visibilityState`, `hasFocus` yang tidak konsisten dengan event), dicek ulang tiap 30 detik; fokus hilang tanpa `blur`; jeda `requestAnimationFrame` > 5 detik.
- Semua pelanggaran dan indikasi masuk `outbox` dengan `clientEventId`, lalu dikirim; server yang menghitung strike.
- Status `diblokir` dari server → keluar ke dashboard dengan lencana *Diblokir*.
- Wake lock layar diminta selama ujian bila didukung.

### 11.6 Ukuran tampilan soal

`useQuestionZoom` (porting v1.6.0):

- Skala 50–300%, langkah 10%; tombol A- / A / A+; cubit dua jari di kartu soal; Ctrl + scroll / cubit touchpad; Ctrl + `+` / `-` / `0`.
- Hanya kartu soal yang diskalakan; header dan timer tidak.
- `preventDefault` pada gestur zoom browser **di dalam kartu soal saja**, sehingga tetap berfungsi di Safe Exam Browser yang mematikan zoom bawaan.
- Nilai disimpan per pengguna di `localStorage`; nilai lama `kecil`/`besar` dikonversi ke 90%/120%.

### 11.7 Safe Exam Browser

- Deteksi lewat user agent untuk menyesuaikan pesan (misalnya tidak meminta layar penuh bila SEB sudah memaksanya).
- Unduhan file `.seb` per ujian ada di area admin (PRD STU-16, P1).

---

## 12. PWA dan Service Worker

- `vite-plugin-pwa` dengan `registerType: 'prompt'`.
- Precache: shell aplikasi dan chunk `/exam` + `/login`. Chunk admin di-cache saat runtime.
- Respons API **tidak** di-cache oleh Service Worker; data offline ujian dikelola Dexie (§11.3).
- Pembaruan versi:
  - Halaman staf: toast *Versi baru tersedia — Muat ulang*.
  - Halaman ujian: pembaruan ditunda sampai tidak ada ujian aktif di Dexie, lalu diterapkan saat siswa kembali ke daftar ujian (PRD 11.3). Pengguna tidak perlu lagi menekan Ctrl+Shift+R.
- Versi build ditampilkan di menu profil dan dikirim di header `X-Client-Version` untuk diagnosis.

---

## 13. Cetak dokumen

- Shell `layouts/print` dengan pratinjau seukuran kertas dan garis batas halaman; dialog cetak hanya lewat tombol *Cetak* (PRD ADM-02).
- Ukuran kertas: A4 (210 × 297 mm), F4 (215 × 330 mm, P1). CSS `@page` dihasilkan sesuai pilihan.
- Margin: Daftar Hadir dan Berita Acara 2 cm atas/bawah, 1 cm kiri/kanan; Kartu Login jarak antar kartu 3 mm (PRD ADM-06).
- Kop dari `GET /admin/school-profile` dan tahun ajaran aktif.
- Urutan: per kelas menurut abjad nama; per ruang menurut kelas lalu nama (PRD ADM-05). Pengurutan dilakukan di server; klien tidak mengurutkan ulang.
- Kartu Login yang memuat password memanggil endpoint dekripsi (izin `credentials:decrypt`); password hanya ada di memori halaman cetak dan dibuang saat halaman ditutup.

---

## 14. Internasionalisasi

- Bahasa: `id` (bawaan) dan `en`. Bahasa Norwegia dari v1.x dihapus; nilai `no` yang tersimpan dialihkan ke `id`.
- File: `src/shared/i18n/<lang>/<namespace>.json`, satu namespace per fitur plus `common` dan `errors`.
- Kunci: `<namespace>.<area>.<item>` dalam snake_case, misalnya `monitoring.device_panel.approve_selected`.
- Format ICU untuk jamak dan variabel: `"pending_answers": "{count, plural, other {# jawaban belum tersimpan}}"`.
- `errors.<code>` untuk setiap kode galat di ARCHITECTURE-BACKEND.md §7.2.
- CI: `i18next-parser` memastikan setiap kunci yang dipakai ada di `id` dan `en`.
- Tanggal dan jam selalu ditampilkan dalam zona waktu tenant (dari `bootstrap`), bukan zona perangkat.

---

## 15. Aksesibilitas

Target WCAG 2.2 AA untuk halaman staf dan halaman ujian (PRD 11.4):

- Semua aksi dapat dilakukan dengan keyboard; fokus terlihat; urutan fokus logis.
- Dialog: fokus terperangkap di dalam, `Esc` menutup (kecuali dialog wajib seperti teguran pengawas), fokus kembali ke pemicu.
- Tanda ragu-ragu, navigasi nomor soal, dan pilihan jawaban punya label ARIA dan status (`aria-pressed`, `aria-checked`).
- Notifikasi realtime diumumkan lewat region `aria-live="polite"`; teguran pengawas `assertive`.
- Kontras teks ≥ 4.5:1; diperiksa otomatis `@axe-core/playwright` di alur e2e.

---

## 16. Katalog komponen bersama

Semua di `src/shared/ui`. Nama dipertahankan dari v1.x.

| Komponen | Perilaku kunci | Rujukan PRD |
| --- | --- | --- |
| `SearchableSelect` | Combobox dapat dicari; opsi `allowCustom` (*Gunakan "…"*); Enter di kotak cari tidak mengirim form; nilai yang tak ada di daftar tetap tampil | MST-05, v1.6.0 |
| `SettingCard` | Ikon + sakelar di atas, judul satu baris, tinggi seragam, keterangan sebagai tooltip dan `aria-describedby` | EXM-02 |
| `BulkSelectControls` | *Pilih Banyak* → *Pilih Semua* + *Batal* | v1.4.0 |
| `SelectAllButton` | Ikon kosong/sebagian/semua; berlaku untuk hasil pencarian saat ini; pilihan yang tersembunyi tetap terpilih | v1.4.0 |
| `ClassGroupPicker` | Kelas berkelompok per tingkat sesuai jenjang tenant, pencarian, pilih semua per grup | ADM-03 |
| `DataTable` | TanStack Table v9, cursor/Semua, pilih banyak, status kosong/memuat/galat | MST-10 |
| `ConfirmDialog` | Pengganti `confirm`; varian destruktif dengan konfirmasi kedua untuk aksi massal | PRC-07 |
| `ViolationToastStack` | Pojok kanan bawah, satu kartu per siswa per ujian, maks. 4 (diblokir didahulukan), tutup otomatis 7 detik kecuali diblokir, "+N lainnya", *Tutup semua* | NTF-01/02 |
| `DeviceNoticeCard` | Daftar gabungan notifikasi perangkat, baris diperbarui per siswa, bunyi sekali per gelombang (maks. tiap 10 detik), info tertutup 20 detik, permintaan izin bertahan | NTF-03 |
| `SystemNoticeCard` | Kartu *Tindakan Sistem* per ujian | NTF-04 |
| `ApprovalWaitingModal`, `ResetLoginModal` | §8 | AUTH-05/06 |
| `ProctorWarningModal` | Modal + bunyi, tombol *Saya Mengerti* | STU-11 |
| `PendingAnswersBanner` | Pita jawaban belum tersimpan + *Kirim sekarang* | STU-06 |
| `QuestionTypeLabel` | Label tipe soal sesuai bahasa | v1.2.1 |
| `MarkdownRenderer` | Markdown + KaTeX + gambar berlebar (`![alt\|lebar](…)`) + audio/video kustom | QB-04/05 |
| `ActAsSwitcher` | Pengalih peran aktif | PRD 3.3 |

---

## 17. Pola form, dialog, dan aksi

- Form: react-hook-form + skema zod di `features/<fitur>/schema.ts`; galat 422 dari server dipetakan ke field lewat `details.fields`.
- Perubahan belum disimpan: peringatan saat meninggalkan halaman/dialog.
- Aksi massal: dialog berisi daftar item terpilih, pencarian, jumlah, dan konfirmasi kedua; hasil menampilkan `processed` dan `skipped` beserta alasannya (PRD 9).
- Aksi destruktif tunggal: `ConfirmDialog` varian destruktif; tidak ada konfirmasi untuk aksi yang mudah dibatalkan.
- Status kosong, memuat, dan galat wajib ada untuk setiap tabel, panel, dan halaman.

---

## 18. Import dan export DOCX

Keputusan PRD: parser DOCX tetap di browser.

- **Import:** porting parser DOCX v1.x ke TypeScript di `features/question-bank/docx-import/` (lokasi kode sumber v1.x: **[Q-004]**); aturan pengenalan format tidak diubah saat porting. JSZip membuka `.docx`, `DOMParser` membaca `word/document.xml`; gambar di dalam dokumen diunggah lewat `POST /admin/media`, lalu soal dikirim sebagai JSON ke `POST /admin/question-packages/{id}/questions/bulk` dengan `duplicate_mode`. Server memvalidasi ulang setiap soal (kunci, opsi kembar, tipe).
- Format yang dikenali mengikuti PRD QB-08 dan template `Template_Import_Soal.docx`; perbaikan keterbatasan v1.4.1 (QB-14) dikerjakan sebagai tugas terpisah.
- **Export:** library `docx`, dimuat hanya saat tombol export diklik (chunk terpisah), menghasilkan format blok `[SOAL]` yang dapat diimpor ulang (PRD QB-10).
- Tes round-trip (export → import) untuk paket 5–400 soal dijalankan di Vitest dengan fixture sintetis.

---

## 19. Pengujian

| Jenis | Alat | Cakupan wajib |
| --- | --- | --- |
| Unit | Vitest | Hook `shared/lib` (antrean offline, zoom, ws-client, authz), parser DOCX, util waktu |
| Komponen | Vitest + Testing Library | Semua komponen §16 |
| E2E | Playwright (Chromium + WebKit) | Alur di bawah |
| Aksesibilitas | `@axe-core/playwright` | Setiap halaman di alur E2E |
| Ukuran bundle | `size-check` | Anggaran §4 |

Alur E2E minimum:

1. Login siswa → konflik perangkat → ajukan reset → disetujui pengawas → masuk.
2. Mulai ujian → putus jaringan → jawab 10 soal → jaringan pulih → semua tersimpan.
3. Pengawas menambah waktu → timer siswa berubah tanpa reload.
4. Paksa kumpul massal dari kartu *Sedang Ujian*.
5. Import DOCX dengan duplikat → *Lewati Duplikat*.
6. Isi Berita Acara → pratinjau → cetak.
7. Admin mengubah `proctor_scope` ke `assigned_only` → pengawas tanpa penugasan kehilangan akses ke panel ujian lain.

---

## 20. Lint dan aturan statis

- ESLint flat config dengan: `@typescript-eslint` (strict), `react-hooks`, `jsx-a11y`, `no-restricted-imports` (`@base-ui/react` di luar `shared/ui`; jalur demo TailAdmin; impor antar-fitur), `no-restricted-globals` / `no-restricted-properties` (`alert`, `confirm`, `prompt`).
- Prettier untuk format.
- `pnpm typecheck` dengan `tsc --noEmit`.
- Larangan string literal JSX di `features/` dan `areas/` lewat aturan `i18next/no-literal-string` (pengecualian: `data-testid`, kelas CSS).

---

## 21. Hal yang wajib diverifikasi

| ID | Yang diverifikasi | Tugas |
| --- | --- | --- |
| FV-01 | TailAdmin 2.5.1 + shadcn/ui Base UI berjalan di satu proyek tanpa konflik token/gaya | F0-23 |
| FV-02 | Anggaran bundle `/exam` < 250 KB gzip tercapai | F0-23, F1 |
| FV-03 | Pinch zoom kartu soal di Safe Exam Browser (Windows dan iOS) | F1 |
| FV-04 | Cache API + URL bertanda tangan (`ignoreSearch`) tetap menampilkan gambar saat offline di Chromium dan WebKit | F1 |

---

## 22. Riwayat dokumen

| Versi | Tanggal | Perubahan |
| --- | --- | --- |
| 1.0 | 30 Nov 2026 | Versi awal |
