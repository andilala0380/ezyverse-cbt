// Dokumen sintetis yang hasilnya harus sama dengan parser v1.6 (kriteria F1-06.2). Hasil v1.6 di
// `v16-results.json` diperoleh dengan menjalankan `docxQuestionParser.ts` v1.6 (commit bddbeec) pada
// dokumen ini; perbedaan yang disengaja (Q-155) diuji di `docx-import.test.ts`.
import { bold, BREAK, image, item, p, PNG, table } from "./docx";

const lines = (text: string) =>
  text
    .trim()
    .split("\n")
    .map((line) => p(line.trim()));

export const IMAGES = { r1: { name: "peta.png", bytes: PNG } };

export const CORPUS: Record<string, string[]> = {
  "templat resmi v1.6": [
    p("TEMPLATE IMPORT SOAL"),
    table([
      [
        p("PETUNJUK & CARA PENULISAN SOAL"),
        ...lines("1. Apa ibukota negara Indonesia?\nA. Jakarta\nB. Bandung\nKunci: A"),
      ].join(""),
    ]),
    ...lines(`
      [SOAL]  (Contoh 1: Pilihan Ganda Tunggal)
      Tipe Soal: PG
      Tingkat Kesulitan: easy
      Pertanyaan:
      Rumus luas segitiga adalah...
      Pilihan Jawaban:
      A. a x t
      B. 1/2 x a x t
      C. 2 x (a + t)
      D. a + t
      Kunci Jawaban: B
      Pembahasan: Setengah dikali alas dikali tinggi (L = 1/2 x a x t).
      [SOAL]  (Contoh 2: Pilihan Ganda Kompleks / Multi-Answer)
      Tipe Soal: multi_answer
      Pertanyaan:
      Manakah yang merupakan unsur murni?
      Pilihan Jawaban:
      A. Emas [Au]
      B. Air [H2O]
      C. Oksigen [O2]
      D. Udara bebas
      Kunci Jawaban: A,C
      [SOAL]  (Contoh 3: Benar / Salah)
      Tipe Soal: true_false
      Pertanyaan:
      Teks Proklamasi dibacakan pada tanggal 17 Agustus 1945.
      Kunci Jawaban: Benar
      Pembahasan: Hari Jumat, 17 Agustus 1945.
      [SOAL]  (Contoh 4: Menjodohkan / Pasangan)
      Tipe Soal: matching
      Pertanyaan:
      Pasangkan nama pahlawan dengan daerah asalnya!
      Pasangan:
      Pangeran Diponegoro = Yogyakarta
      Cut Nyak Dien = Aceh
      Pattimura = Maluku
      [SOAL]  (Contoh 5: Uraian / Esai)
      Tipe Soal: essay
      Pertanyaan:
      Jelaskan dampak pemanasan global!
      Pembahasan: Pencairan gletser dan pemuaian termal air laut.
      [SOAL]  (Contoh 6: Benar / Salah Majemuk)
      Tipe Soal: Benar Salah Majemuk
      Pertanyaan:
      Tentukan setiap pernyataan Benar atau Salah.
      Pernyataan:
      A. Matahari merupakan pusat tata surya = B
      B. Bulan adalah planet terdekat dari Bumi = S
      C. Jupiter adalah planet terbesar = B
      © GoCBT Assessment System — Template Format Soal Resmi Tanpa Kolom
    `),
  ],
  "soal bernomor": lines(`
    1. Ibu kota Indonesia adalah
    A. Jakarta
    B. Bandung
    C. Surabaya
    Kunci: A
    2. Bilangan prima adalah
    a) 2
    b) 4
    c) 5
    Jawaban: A, C
    3. Bumi itu bulat.
    A. Benar
    B. Salah
    Kunci: A
    4. Jelaskan daur air.
    Pembahasan: Penguapan lalu hujan.
  `),
  "bentuk nomor lain": lines(`
    No. 1 Berapa dua tambah dua?
    (A) 3
    (B) 4
    Kunci Jawaban: B
    Nomor 2. Berapa tiga kali tiga?
    [A] 9
    [B] 6
    Key: A
  `),
  "penanda SOAL lain": lines(`
    === SOAL 1 ===
    Warna langit cerah?
    A. Biru
    B. Hijau
    Kunci: A
    ### Soal 2
    Warna daun?
    A. Biru
    B. Hijau
    Kunci: B
    Butir Soal 3: Warna salju?
    A. Putih
    B. Hitam
    Kunci: A
  `),
  "opsi sebaris dan kunci menempel": lines(`
    1. Ibu kota Jepang?
    A. Tokyo  B. Osaka  C. Kyoto  D. Nara Kunci: A
    2. Luas lapangan 20 m kali 20 m adalah
    A. 200 m²
    B. 400 m²Kunci Jawaban: B
  `),
  "ringkasan kunci dengan soal lain di tengah": lines(`
    1. Satu tambah satu?
    A. 2
    B. 3
    2. Satu kali satu?
    A. 2
    B. 1
    Kunci: B
  `),
  "gambar di bawah soal dan ganti baris": [
    p("1. Perhatikan peta berikut."),
    p(image("r1", "Peta")),
    p("Kota manakah", BREAK, "yang ditunjuk?"),
    p("A. Medan", BREAK, "B. Padang", BREAK, "Kunci: B"),
  ],
  "tebal dan miring": [
    p("[SOAL]"),
    p("Tipe Soal: PG"),
    p("Pertanyaan:"),
    p("Kata ", bold("tebal"), " berarti"),
    p("A. ", bold("kuat")),
    p("B. lemah"),
    p("Kunci: A"),
  ],
  "opsi dari daftar Word": [
    p("[SOAL 1]"),
    p("Tipe Soal: PG"),
    p("Ibu kota Prancis?"),
    p("Pilihan Jawaban:"),
    item(2, "Paris"),
    item(2, "London"),
    item(2, "Roma"),
    p("Kunci: A"),
  ],
  "opsi ditata di dalam tabel": [
    p("1. Hewan yang bertelur?"),
    table(["A. Ayam", "B. Kucing"], ["C. Sapi", "D. Kambing"]),
    p("Kunci: A"),
  ],
  "keterangan di baris penanda": lines(`
    [SOAL] Tipe: essay
    Sebutkan tiga warna primer.
    Pembahasan: Merah, kuning, biru.
    [SOAL] Tipe: PG
    Dua kali tiga?
    A. 5
    B. 6
    Kunci: B
  `),
  "B/S Majemuk dengan kunci berurutan": lines(`
    [SOAL]
    Tipe Soal: BS Majemuk
    Nilai setiap pernyataan.
    Pernyataan:
    A. Air mengalir ke atas
    B. Api panas
    Kunci Jawaban: S, B
  `),
  "menjodohkan tanpa judul pasangan": lines(`
    [SOAL]
    Tipe Soal: jodoh
    Pasangkan.
    Satu = One
    Dua = Two
  `),
  "tabel dengan kolom opsi terpisah": [
    table(
      ["No", "Tipe Soal", "Pertanyaan", "Opsi A", "Opsi B", "Opsi C", "Kunci", "Pembahasan"],
      ["1", "PG", "Dua tambah dua?", "3", "4", "5", "B", "Hitung jari"],
      ["2", "PGK", "Bilangan genap?", "2", "3", "4", "A,C", ""],
      ["3", "BS", "Api itu dingin.", "", "", "", "Salah", ""],
      ["4", "essay", "Jelaskan gravitasi.", "", "", "", "", "Gaya tarik"],
    ),
  ],
  "tabel dengan satu kolom opsi": [
    table(
      ["Soal", "Tipe", "Pilihan", "Kunci Jawaban"],
      ["Ibu kota Bali?", "PG", `${p("A. Denpasar")}${p("B. Kuta")}`, "A"],
      ["Pasangkan.", "matching", `${p("Satu = One")}${p("Dua = Two")}`, ""],
      ["Nilai pernyataan.", "BSM", `${p("A. Api panas = B")}${p("B. Es panas = S")}`, ""],
    ),
  ],
};
