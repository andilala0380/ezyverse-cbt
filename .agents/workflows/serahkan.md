---
description: Siapkan pull request untuk tugas yang sudah lulus /cek-dod, memakai templat PR di docs/AGENT.md §7.3.
---

# /serahkan

1. Pastikan `/cek-dod` terakhir lulus untuk commit `HEAD`. Bila belum atau ada commit baru setelahnya, jalankan `/cek-dod` dulu.
2. Ubah status tugas di `docs/TASKLIST.md` menjadi `REVIEW` dan commit perubahan itu.
3. Susun deskripsi PR dengan templat AGENT.md §7.3: Tugas, Rujukan, Rencana, Perubahan (migrasi, izin, event, kode galat), Bukti uji, Checklist DoD, Pertanyaan terbuka.
4. Tampilkan deskripsi PR ke pengguna.
5. **Minta persetujuan sebelum** menjalankan `git push -u origin <branch>`. Jangan pernah memakai `--force`.
6. Setelah disetujui dan push berhasil, buat PR dengan `gh pr create --base main --title "<tipe>(<lingkup>): <ringkasan> [<ID>]" --body-file <file sementara>` bila `gh` tersedia; bila tidak, berikan teks deskripsi untuk disalin pengguna.
7. Jangan mengubah status menjadi `DONE`. Status itu diberikan reviewer manusia setelah merge.
