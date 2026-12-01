---
description: Kerjakan satu tugas TASKLIST (contoh /kerjakan-tugas F0-07) dari rencana sampai bukti uji, mengikuti docs/AGENT.md.
---

# /kerjakan-tugas <ID>

Prasyarat: percakapan baru, Planning Mode aktif, ID tugas diberikan pengguna. Bila ID tidak diberikan, minta ID lalu berhenti.

## Tahap 1 — Persiapan

1. Baca baris tugas `<ID>` di `docs/TASKLIST.md`. Bila statusnya bukan `READY`, atau ada dependensi yang belum `DONE`, laporkan dan berhenti.
2. Baca semua rujukan tugas: ID requirement di `docs/PRD.md`, bagian `BE §` / `FE §` di dokumen arsitektur, dan ADR terkait di `docs/adr/`.
3. Periksa `git status`. Bila ada perubahan yang belum di-commit, laporkan dan berhenti.
4. Buat branch `<tipe>/<ID>-<deskripsi-pendek>` dari `main` terbaru.
5. Ubah status tugas di `docs/TASKLIST.md` menjadi `IN_PROGRESS` dan isi kolom Pelaksana dengan `agen-antigravity`.

## Tahap 2 — Implementation Plan (tunggu persetujuan)

Buat Implementation Plan dengan bagian persis berikut. Bagian yang tidak relevan diisi "tidak ada".

```markdown
# <ID> — <judul tugas>

## Rujukan
- PRD: ...
- Arsitektur: BE §..., FE §...
- ADR: ...

## Ruang lingkup
- Termasuk: ...
- Tidak termasuk: ...

## File yang diubah atau dibuat
| File | Perubahan |

## Migrasi database
- Nama file, tabel, RLS (ENABLE + FORCE + tenant_isolation), indeks, expand–contract

## Izin, rute, dan kebijakan
- Rute baru beserta izin (`.perm` / `.public`)
- Izin/kebijakan baru (hanya bila disebut tugas)

## Event realtime dan kode galat
- Event (harus ada di PRD 7.3) dan kode galat (harus ada di BE §7.2)

## Dependensi baru
- (harus ada di daftar BE §3 / FE §2; selain itu ADR)

## Rencana uji
- Unit / repository / isolasi / otorisasi / kontrak / E2E: daftar kasus

## Pertanyaan terbuka
- Q-xxx atau "tidak ada"
```

6. Bila ada pertanyaan terbuka yang memblokir, jalankan prosedur `/tanya`, ubah status tugas menjadi `BLOCKED`, dan berhenti.
7. Minta pengguna meninjau rencana. **Jangan mengubah kode sebelum disetujui.** Revisi rencana bila pengguna memberi komentar.

## Tahap 3 — Implementasi

8. Buat Task List artifact dari bagian "File yang diubah" dan "Rencana uji".
9. Tulis tes yang membuktikan perilaku lebih dulu bila memungkinkan, lalu implementasi.
10. Untuk tabel tenant baru gunakan skill `tabel-tenant`; untuk rute baru gunakan skill `rute-api`.
11. Commit kecil dengan format `<tipe>(<lingkup>): <ringkasan> [<ID>]`.

## Tahap 4 — Verifikasi

12. Jalankan `/cek-dod`.
13. Perbaiki semua kegagalan. Jangan menonaktifkan lint, tes, atau pemeriksaan untuk meloloskannya.

## Tahap 5 — Walkthrough

14. Buat Walkthrough berisi: ringkasan perubahan, daftar commit, hasil setiap perintah `/cek-dod` (jumlah tes lulus/gagal), checklist DoD AGENT.md §5 yang sudah dicentang, dan hal yang perlu diperhatikan reviewer.
15. Sarankan pengguna menjalankan `/serahkan`.
