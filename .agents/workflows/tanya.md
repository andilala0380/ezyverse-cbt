---
description: Catat pertanyaan terbuka atau konflik dokumen ke docs/QUESTIONS.md sesuai format AGENT.md §4.2, lalu tandai tugas BLOCKED.
---

# /tanya

Dipakai saat informasi yang dibutuhkan tidak ada di dokumen kontrak, atau dua dokumen bertentangan.

1. Baca `docs/QUESTIONS.md` dan cari pertanyaan serupa yang sudah ada. Bila ada, rujuk ID itu dan jangan membuat yang baru.
2. Tentukan ID berikutnya (`Q-` + nomor tiga digit setelah nomor terbesar).
3. Tambahkan entri di akhir file dengan format:

```markdown
## Q-NNN · OPEN · <tanggal hari ini YYYY-MM-DD>
- Tugas: <ID tugas>
- Dokumen: <dokumen dan bagian, sebutkan keduanya bila konflik>
- Pertanyaan: <satu pertanyaan yang bisa dijawab singkat>
- Dampak bila salah: <akibat nyata bagi siswa, sekolah, atau keamanan>
- Opsi yang terlihat: (a) ..., (b) ...
- Jawaban: (diisi pemilik produk)
```

4. Ubah status tugas di `docs/TASKLIST.md` menjadi `BLOCKED (Q-NNN)`.
5. Commit hanya dua file itu dengan pesan `docs(questions): Q-NNN <ringkasan> [<ID tugas>]`.
6. Tampilkan pertanyaan ke pengguna dan berhenti pada bagian yang terblokir. Bila ada bagian tugas lain yang tidak terdampak, tanyakan apakah boleh dilanjutkan.

Jangan memilih jawaban sendiri, walaupun salah satu opsi tampak jelas.
