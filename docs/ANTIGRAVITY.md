# Panduan Antigravity IDE untuk Ezyverse CBT v2.0

Versi: 1.0 · 30 Nov 2026
Untuk: pemilik produk dan developer yang menjalankan agen Antigravity di repositori Ezyverse CBT.

Panduan ini menjelaskan cara memasang konfigurasi agen (rules, workflows, skills) yang menerjemahkan dokumen kontrak Ezyverse CBT ke Antigravity IDE, mengatur kebijakan eksekusi yang aman, dan menjalankan satu tugas TASKLIST dari awal sampai pull request.

---

## 1. Isi paket

```text
AGENTS.md                         petunjuk singkat untuk semua agen coding (dimuat otomatis)
.agents/
  rules/
    00-protokol.md                always_on  — menyisipkan docs/AGENT.md utuh + aturan artifact
    10-backend.md                 glob       — crates/**, bins/**, xtask/**, tests/**
    20-database.md                glob       — migrations/**, adapter postgres, .sqlx/**
    30-otorisasi.md               glob       — policies/**, authz, cedar, routes, tests/authz
    40-frontend.md                glob       — frontend/**
    50-keamanan-privasi.md        model_decision — password, token, data siswa, upload, AI
  workflows/
    ambil-tugas.md                /ambil-tugas
    kerjakan-tugas.md             /kerjakan-tugas <ID>
    cek-dod.md                    /cek-dod
    tanya.md                      /tanya
    spike.md                      /spike <ID>
    serahkan.md                   /serahkan
  skills/
    tabel-tenant/SKILL.md         dipakai agen saat membuat tabel tenant baru
    rute-api/SKILL.md             dipakai agen saat menambah endpoint
docs/
  AGENT.md  ARCHITECTURE-BACKEND.md  ARCHITECTURE-FRONTEND.md  TASKLIST.md
  ANTIGRAVITY.md                  dokumen ini
  PRD.md                          ekspor dari dokumen PRD (langkah 3.3)
  QUESTIONS.md  adr/              dibuat di tugas F0-01
```

Cara kerja singkat:

| Jenis | Kapan aktif | Dipakai untuk |
| --- | --- | --- |
| Rule `always_on` | Setiap giliran | Protokol kerja (AGENT.md) yang tidak boleh dilupakan agen |
| Rule `glob` | Saat agen membaca/mengubah file yang cocok | Aturan teknis per area, ringkas, menunjuk ke bagian dokumen arsitektur |
| Rule `model_decision` | Saat agen menilai tugas relevan dari deskripsinya | Aturan keamanan dan privasi |
| Workflow | Saat Anda mengetik `/nama` | Prosedur yang Anda picu: ambil tugas, kerjakan, cek, serahkan |
| Skill | Saat agen menilai relevan | Pola berulang: tabel tenant, rute API |

Dokumen arsitektur tidak disisipkan utuh ke rule karena ukurannya melebihi batas per file rule (24.000 byte); rule hanya memuat aturan wajib dan nomor bagian yang harus dibaca agen.

---

## 2. Prasyarat

| Kebutuhan | Keterangan |
| --- | --- |
| Antigravity **IDE** | Saat Antigravity memperbarui diri ke Antigravity 2.0 (aplikasi desktop terpisah), pilih untuk tetap menyimpan Antigravity IDE. Workflow `.agents/workflows/` di paket ini ditujukan untuk IDE. |
| Lokasi repositori | VM Debian di Proxmox (tempat Docker, Rust, dan Node berjalan). Buka dari Windows lewat Remote SSH bila fitur itu tersedia di versi IDE Anda; bila tidak, jalankan IDE langsung di lingkungan yang memiliki toolchain. |
| Toolchain di VM | Rust stable + `cargo-sqlx`, Docker + Compose, Node LTS + pnpm, `gh` (opsional, untuk `/serahkan`) |
| Git | Repositori sudah di-clone; `main` terlindungi (PR wajib) |

---

## 3. Memasang konfigurasi

### 3.1 Salin file

Ekstrak paket ke **root** repositori sehingga `AGENTS.md`, `.agents/`, dan `docs/` berada di tingkat teratas. Commit semuanya, kecuali Anda ingin rule hanya berlaku di mesin Anda.

### 3.2 Buka workspace di root

Buka folder root repositori sebagai workspace, **bukan** subfolder seperti `crates/` atau `frontend/`. Antigravity memuat rule dari folder workspace ke atas sampai root repositori; rule di bawah folder workspace tidak dimuat.

### 3.3 Ekspor PRD

Ekspor dokumen *PRD — Ezyverse CBT Multi-Tenant (Rust Edition)* ke Markdown dan simpan sebagai `docs/PRD.md`. Ulangi setiap kali PRD berubah, lalu commit dengan pesan `docs(prd): sinkronkan PRD <tanggal>`.

### 3.4 Verifikasi rule dan workflow terbaca

1. Buka menu **…** di panel agen → **Customizations** → tab **Rules**. Pastikan enam rule `00`–`50` tampil di bagian Workspace.
2. Di kotak chat agen, ketik `/`. Pastikan enam workflow tampil: `ambil-tugas`, `kerjakan-tugas`, `cek-dod`, `tanya`, `spike`, `serahkan`.
3. Uji rule always_on: tanyakan *"Sebutkan tiga butir aturan keras isolasi tenant menurut protokol."* Jawaban harus mengutip AGENT.md §8.1.

Bila rule tidak tampil, lihat §9.

---

## 4. Pengaturan agen yang disarankan

Nama menu dapat sedikit berbeda antar versi dan antara Windows dan macOS/Linux; pilih opsi dengan arti yang sama.

| Pengaturan | Nilai | Alasan |
| --- | --- | --- |
| Mode agen untuk tugas TASKLIST | **Planning** | Implementation Plan wajib ditinjau sebelum kode diubah (rule 00) |
| Mode untuk pertanyaan atau perubahan satu baris | Fast | Tidak perlu artifact |
| Artifact Review / Plan Review Policy | **Request Review** (tinjau setiap rencana) selama Fase 0 dan untuk tugas autentikasi, RLS, otorisasi, migrasi | Kesalahan di area ini mahal |
| Terminal Command Auto Execution | **Request Review** + Allow List | Perintah baca dan uji berjalan tanpa prompt; sisanya ditanyakan |
| Allow List (contoh) | `cargo fmt`, `cargo clippy`, `cargo test`, `cargo sqlx prepare --workspace --check`, `cargo xtask`, `pnpm --dir frontend lint`, `pnpm --dir frontend typecheck`, `pnpm --dir frontend test`, `pnpm --dir frontend build`, `git status`, `git diff`, `git log` | Semua hanya membaca kode atau menjalankan tes lokal |
| Deny List (contoh) | `rm -rf`, `git push --force`, `git reset --hard`, `docker system prune`, `psql` ke host selain kontainer dev, perintah `DROP` di luar migrasi | Mencegah kerusakan yang tidak bisa dibatalkan |
| Akses file di luar workspace | Mati atau tanya | Rahasia dan data lain di VM tidak ikut terbaca |
| Browser JavaScript Execution | Request Review | |
| Model | Model dengan penalaran tertinggi yang tersedia untuk Fase 0; model cepat boleh untuk tugas UI sederhana | |

Catatan:

- Penanda `// turbo` di workflow `/cek-dod` hanya berlaku pada langkah pemeriksaan dan tes; perintah lain tetap meminta persetujuan.
- Ada laporan di forum pengguna (Antigravity IDE 2.5.5, Windows) bahwa entri Allow List berpindah dan tidak lagi berlaku setelah IDE di-restart. Periksa kembali daftar Anda setelah restart.

---

## 5. Alur kerja harian

### 5.1 Satu tugas, satu percakapan

```text
/ambil-tugas  →  pilih ID  →  percakapan baru  →  /kerjakan-tugas F0-07
   →  tinjau Implementation Plan  →  agen implementasi  →  /cek-dod
   →  tinjau Walkthrough + diff  →  /serahkan  →  review PR  →  merge  →  ubah status DONE
```

Contoh prompt:

```text
/kerjakan-tugas F0-07
```

Bila agen berhenti karena informasi tidak ada, ia menjalankan `/tanya` dan menandai tugas `BLOCKED`. Jawab pertanyaan langsung di `docs/QUESTIONS.md` (ubah status menjadi `ANSWERED`), lalu bila jawabannya mengubah dokumen kontrak, perbarui dokumen tersebut lewat ADR atau PR dokumen dan ubah status pertanyaan menjadi `APPLIED`.

### 5.2 Spike

```text
/spike S-01
```

Hasil spike berupa ADR berstatus `Proposed` di branch terpisah. Anda yang mengubahnya menjadi `Accepted` setelah membaca angka pengukurannya. Spike S-01, S-02, S-04, S-05, dan S-06 dapat dijalankan paralel (§6).

### 5.3 Perintah slash

| Perintah | Kegunaan | Mengubah file? |
| --- | --- | --- |
| `/ambil-tugas` | Daftar kandidat tugas siap + rekomendasi | Tidak |
| `/kerjakan-tugas <ID>` | Siklus lengkap satu tugas | Ya, di branch tugas |
| `/cek-dod` | Semua pemeriksaan DoD + laporan | Tidak |
| `/tanya` | Catat pertanyaan, tandai BLOCKED | `docs/QUESTIONS.md`, `docs/TASKLIST.md` |
| `/spike <ID>` | Eksperimen + ADR | Branch `spike/…` dan `docs/…-adr` |
| `/serahkan` | Deskripsi PR, push (dengan izin), buat PR | `docs/TASKLIST.md` |

---

## 6. Menjalankan beberapa agen sekaligus

Agent Manager memungkinkan beberapa agen bekerja bersamaan. Agar tidak saling menimpa file:

1. Buat satu **git worktree** per tugas:

```bash
git worktree add ../ezcbt-S-01 -b spike/S-01-rls-pgbouncer main
git worktree add ../ezcbt-S-05 -b spike/S-05-cedar main
```

2. Buka setiap worktree sebagai workspace terpisah di Agent Manager. Rule dan workflow ikut terbawa karena sudah di-commit.
3. Hanya jalankan paralel tugas yang dependensinya sudah `DONE` dan tidak menyentuh file yang sama (lihat kolom Bergantung di TASKLIST).
4. Satu orang tetap meninjau setiap Implementation Plan; jangan menyetujui rencana paralel tanpa membacanya.
5. Lingkungan dev (Docker Compose) bersama: beri nama proyek Compose berbeda per worktree (`COMPOSE_PROJECT_NAME=ezcbt-s01`) agar port dan volume tidak bentrok.

---

## 7. Meninjau artifact

### 7.1 Implementation Plan — periksa sebelum menyetujui

- [ ] ID tugas dan rujukan PRD/BE/FE benar; ruang lingkup tidak melebihi tugas.
- [ ] Tidak ada endpoint, kolom, izin, event, kode galat, atau angka yang tidak ada di dokumen.
- [ ] Tabel tenant baru: `tenant_id`, kunci komposit, RLS ENABLE + FORCE, masuk suite isolasi.
- [ ] Rute baru: izin dideklarasikan; tes otorisasi positif dan negatif terdaftar.
- [ ] Tidak ada dependensi baru di luar daftar BE §3 / FE §2.
- [ ] Rencana uji memakai PostgreSQL nyata untuk repository, bukan mock.
- [ ] Untuk logika waktu dan penilaian: rencananya *porting dari v1.6*, bukan aturan baru.

Beri komentar langsung pada artifact bila ada yang salah; agen akan merevisi rencana sebelum menulis kode.

### 7.2 Diff dan Walkthrough

- [ ] Walkthrough memuat hasil setiap perintah `/cek-dod` (angka lulus/gagal), bukan hanya klaim.
- [ ] Tidak ada `unwrap()`/`expect()` di kode non-tes, tidak ada string UI tertanam.
- [ ] Tidak ada data pribadi nyata, rahasia, atau file `.env` berisi nilai.
- [ ] `docs/TASKLIST.md` diperbarui ke `REVIEW`.

---

## 8. Menjaga konfigurasi tetap selaras dengan dokumen

| Bila yang berubah | Lakukan |
| --- | --- |
| `docs/AGENT.md` | Tidak perlu apa-apa; rule 00 menyisipkannya otomatis. Pastikan ukurannya tetap < 24.000 byte. |
| Bagian aturan wajib di ARCHITECTURE-*.md | Perbarui ringkasan di rule 10–40 yang terkait, dalam PR yang sama dengan ADR |
| PRD | Ekspor ulang `docs/PRD.md` (§3.3) |
| Pola kerja berulang baru | Minta agen membuat workflow atau skill baru dari percakapan yang berhasil, lalu tinjau sebelum di-commit |

Batasan Antigravity yang perlu diingat: file rule maksimal 24.000 byte; rule global dan `always_on` berbagi anggaran 20.000 token (bila terlampaui, file terbesar diturunkan menjadi penunjuk); workflow maksimal 12.000 karakter per file; hanya file `.md` langsung di `.agents/rules/` yang dipindai (tidak rekursif).

---

## 9. Pemecahan masalah

| Gejala | Penyebab umum | Solusi |
| --- | --- | --- |
| Rule tidak tampil di Customizations | Frontmatter `trigger` tidak ada atau salah tulis (misalnya `alwaysOn`); rule seperti itu dibuang tanpa pesan | Gunakan `always_on`, `glob`, `model_decision`, atau `manual` persis |
| Rule tidak tampil padahal frontmatter benar | Workspace dibuka di subfolder, atau file diletakkan di sub-subfolder `.agents/rules/<folder>/` | Buka root repositori; letakkan file langsung di `.agents/rules/` |
| Konfigurasi lama di `.agent/` (tanpa s) | Nama folder lama | Masih diterima, tetapi pindahkan ke `.agents/` agar seragam |
| Agen mengabaikan langkah workflow | Agen tidak membaca file workflow | Tambahkan di prompt: "Baca dan ikuti `.agents/workflows/kerjakan-tugas.md` langkah demi langkah" |
| Agen tidak tahu aturan backend saat merencanakan | Rule `glob` baru aktif setelah agen menyentuh file yang cocok | Templat rencana di `/kerjakan-tugas` memaksa agen membaca rujukan BE/FE lebih dulu; bila perlu sebut `@10-backend` di prompt |
| Perintah aman tetap meminta izin | Allow List tidak terbaca atau berpindah setelah restart | Periksa ulang daftar (§4); setujui manual sementara |
| Agen ingin `git push` sendiri | Pengaturan eksekusi terlalu longgar | Pertahankan Request Review; rule 00 butir 5 juga melarangnya |

---

## 10. Sumber

- [Antigravity — Rules](https://antigravity.google/docs/rules)
- [Antigravity IDE — Workflows](https://www.antigravity.google/docs/ide/workflows)
- [Antigravity — Skills](https://antigravity.google/docs/skills)
- [Antigravity — Artifact review, Planning dan Fast Mode](https://www.antigravity.google/docs/artifact-review)
- [Antigravity — Settings](https://antigravity.google/docs/settings?tab=ide)
- [Antigravity — Migrasi workflows ke skills](https://antigravity.google/docs/migration/workflows-to-skills)
- [Introducing Google Antigravity 2.0](https://antigravity.google/blog/introducing-google-antigravity-2)
- [Forum: Allow List berpindah setelah restart (IDE 2.5.5)](https://discuss.ai.google.dev/t/bug-allow-list-terminal-commands-entries-are-moved-to-terminal-commands-after-ide-restart/178583)
