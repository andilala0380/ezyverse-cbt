# ADR-0017 — Penyimpanan ujian di perangkat siswa

Tanggal: 2026-12-28
Tugas: F1-13.3
Mengubah: ARCHITECTURE-FRONTEND.md §2 (alat uji), §11.3 (tabel Dexie dan aturan penghapusan)
Rujukan: Q-150 (jawaban (a)); PRD STU-06, 6.6, 10.5; FE §4, §12

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

FE §11.3 menetapkan database Dexie per siswa untuk jawaban yang belum terkirim. Empat hal di bagian itu belum cocok dengan keputusan sesudahnya:

- Tabel `papers` menyimpan paper JSON. Q-150 memutuskan soal tidak dapat dibuka saat offline, sehingga salinan itu tidak pernah dibaca, tetapi tertinggal di komputer yang dipakai bersama.
- Tabel `answers` tidak punya kolom ragu-ragu, padahal tanda itu ikut dikirim bersama jawaban (Q-145).
- Database dihapus setelah submit dikonfirmasi, padahal seorang siswa dapat punya lebih dari satu ujian di perangkat yang sama.
- IndexedDB tidak ada di jsdom, sehingga perilaku ini tidak dapat diuji tanpa pengganti.

## Keputusan

**Isi database** `ezcbt-exam-<tenantId>-<userId>`:

| Tabel | Kunci | Kolom |
| --- | --- | --- |
| `papers` | `participantId` | `examId`, `fetchedAt`; tanpa isi soal |
| `answers` | `[participantId+questionId]` | `value`, `doubtful`, `version`, `status`, `updatedAt` |
| `outbox` | `clientEventId` | `participantId`, jenis `submit`, `createdAt` |

F1-14.2 menambah jenis pelanggaran dan indikasi ke `outbox`.

**Penghapusan.** Data dihapus per peserta: setelah submit diterima, setelah batas pengumpulan lewat, atau saat daftar ujian menunjukkan ujian itu sudah selesai, terlewat, atau tidak ada lagi. Database dihapus bersama ujian terakhirnya. Data peserta yang diblokir tetap disimpan, karena pengawas dapat membuka blokirnya.

**Penyimpanan tidak pernah menghalangi ujian.** Bila IndexedDB diblokir, penuh, atau tidak menjawab dalam 3 detik, jawaban hanya disimpan di memori, dan pita memberi tahu siswa agar tidak menutup halaman.

**Dimuat terpisah.** Dexie hanya diimpor secara dinamis dan masuk precache PWA. Penjaga chunk (ADR-0010 C) menggagalkan build bila Dexie masuk JS awal `/exam` atau `/login`.

**Alat uji.** `fake-indexeddb` 6.2 dipakai hanya di tes Vitest (`devDependencies`), tidak ikut ke build.

## Alternatif

- **Paper tetap disimpan.** Baru berguna bila soal dapat dibuka offline, yang ditolak di Q-150.
- **Menguji hanya lewat Playwright.** Kasus seperti penyimpanan yang menggantung dan pergantian siswa sulit dibuat ulang di sana, dan E2E belum berjalan di CI.
- **`localStorage` tanpa Dexie.** Kapasitasnya sekitar 5 MB dan penulisannya menahan tampilan.

## Konsekuensi

- Jawaban siswa tersimpan tanpa enkripsi di browser sampai ujian terkumpul. Pengguna lain di aplikasi tidak dapat membukanya, tetapi orang yang memegang komputer itu dapat membacanya lewat alat pengembang browser.
- Komputer yang tidak pernah dipakai lagi oleh siswa yang sama tetap menyimpan jawabannya sampai data browser dibersihkan.
- JS awal `/exam` 232 KB dari anggaran 250 KB.

## Status

Accepted — disetujui pemilik produk pada 2026-12-28.
