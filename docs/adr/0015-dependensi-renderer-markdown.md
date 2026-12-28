# ADR-0015 — Dependensi renderer Markdown dan KaTeX

Tanggal: 2026-12-28
Tugas: F1-05.5
Mengubah: ARCHITECTURE-FRONTEND.md §2 (tabel stack, baris Konten)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

FE §2 menulis "KaTeX, renderer Markdown internal (porting v1.x)", dan kriteria F1-05.5 meminta aturan render tidak berubah dari v1.x. Renderer v1.6 (`components/common/MarkdownRenderer.tsx`, commit `bddbeec`) dibangun di atas `react-markdown`, `remark-math`, `rehype-katex`, dan `@tailwindcss/typography`, yang tidak ada di FE §2.

`remark-math` 6 dan `rehype-katex` 7 (versi terbaru) meminta KaTeX 0.16, yang terkena GHSA-238p-pmpm-9mq7. `@tailwindcss/typography` 0.5.20 mengunci `postcss-selector-parser` 6.0.10, yang terkena GHSA-rj75-hqrm-r3gf dan GHSA-67xj-gfww-g738. CI menjalankan `pnpm audit` tanpa ambang.

## Keputusan

Opsi (a) dari Q-147:

| Paket | Versi | Dipakai untuk |
| --- | --- | --- |
| `react-markdown` | 10.1 | Markdown menjadi elemen React, tanpa HTML mentah |
| `remark-math`, `rehype-katex` | 6.0, 7.0 | `$…$` dan `$$…$$` |
| `katex` | 0.19 | Rumus dan fonnya |
| `@tailwindcss/typography` | 0.5 (alat build) | Gaya `prose` |

- **Override pnpm:** semua `katex` di bawah 0.19 menjadi `^0.19.3`, dan `postcss-selector-parser` milik `@tailwindcss/typography` menjadi `^6.1.6`. Keduanya dihapus begitu paket induknya memperbarui dependensi.
- **Dimuat terpisah:** isi renderer hanya diimpor secara dinamis oleh `MarkdownRenderer`. Penjaga chunk (ADR-0010 C) menggagalkan build bila `katex` atau `react-markdown` masuk JS awal `/exam` atau `/login`.
- **Offline:** chunk renderer, CSS, dan fon `woff2` KaTeX masuk precache PWA begitu ada halaman yang memakainya.
- **Media:** hanya `media:{id}` di peta `media` dari server yang dimuat. Jenisnya dari awalan `Audio:` atau `Video:`.

## Alternatif

- **Parser Markdown sendiri.** Lebih kecil, tetapi kesamaan dengan v1.6 tidak terjamin dan kodenya harus dirawat sendiri.
- **Media dari `https://` tetap dimuat seperti v1.6.** Ditolak di Q-147: perangkat siswa menghubungi server luar saat ujian, dan medianya hilang saat offline.
- **KaTeX 0.16 tanpa override.** Ditolak: `pnpm audit` gagal.

## Konsekuensi

- Chunk renderer sekitar 120 KB gzip, diunduh sekali. JS awal `/exam` 220 KB dari anggaran 250 KB.
- Tes membandingkan 19 contoh konten dengan keluaran paket v1.6 (KaTeX 0.16): struktur HTML dan MathML-nya sama persis.
- Migrasi v1.x harus menulis awalan `Audio:` atau `Video:` pada tautan berekstensi audio atau video, dan melaporkan konten yang memakai URL luar.
- Rumus blok mendapat `tabindex="0"`, tambahan terhadap v1.6, agar rumus panjang dapat digulir dengan keyboard.

## Status

Accepted — disetujui pemilik produk pada 2026-12-28.
