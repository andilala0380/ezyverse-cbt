// Templat import soal Word (FE §18): satu contoh per tipe dalam format blok `[SOAL]` seperti v1.6.
// Dibuat di browser dengan JSZip, jadi tidak ada berkas biner di repositori.
import JSZip from "jszip";

import { escapeXml, XML_HEAD } from "../ooxml";

export const DOCX_MIME = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

const GUIDE = [
  "Petunjuk: tulis soal ke bawah, satu keterangan per baris, lalu ganti contoh di bawah ini.",
  "Cara singkat: tulis nomor dan soal (1. …), pilihan (A. … B. …), lalu Kunci: A.",
  "Cara lengkap: awali setiap soal dengan [SOAL] seperti contoh berikut.",
  "Kunci: B untuk Pilihan Ganda, A,C untuk Pilihan Ganda Kompleks, Benar atau Salah untuk Benar/Salah.",
  "Gambar: tempel di bawah soal atau pilihan jawaban. Rumus: tulis LaTeX, misalnya $\\frac{1}{2}$.",
];

const EXAMPLES: string[][] = [
  [
    "Tipe Soal: Pilihan Ganda",
    "Pertanyaan:",
    "Sebuah segitiga memiliki alas a dan tinggi t. Rumus luasnya adalah …",
    "Pilihan Jawaban:",
    "A. a × t",
    "B. ½ × a × t",
    "C. 2 × (a + t)",
    "D. a + t",
    "Kunci Jawaban: B",
    "Pembahasan: Luas segitiga adalah setengah dikali alas dikali tinggi.",
  ],
  [
    "Tipe Soal: Pilihan Ganda Kompleks",
    "Pertanyaan:",
    "Manakah yang termasuk unsur? Pilih semua yang benar.",
    "Pilihan Jawaban:",
    "A. Emas",
    "B. Air",
    "C. Oksigen",
    "D. Udara",
    "Kunci Jawaban: A,C",
  ],
  [
    "Tipe Soal: Benar/Salah",
    "Pertanyaan:",
    "Proklamasi Kemerdekaan Indonesia dibacakan pada 17 Agustus 1945.",
    "Kunci Jawaban: Benar",
  ],
  [
    "Tipe Soal: Menjodohkan",
    "Pertanyaan:",
    "Pasangkan pahlawan nasional dengan daerah asalnya.",
    "Pasangan:",
    "Pangeran Diponegoro = Yogyakarta",
    "Cut Nyak Dien = Aceh",
    "Pattimura = Maluku",
  ],
  [
    "Tipe Soal: Uraian",
    "Pertanyaan:",
    "Jelaskan dampak pemanasan global terhadap permukaan air laut.",
    "Pembahasan: Menyebut es yang mencair dan air laut yang memuai.",
  ],
  [
    "Tipe Soal: Benar/Salah Majemuk",
    "Pertanyaan:",
    "Tentukan benar atau salah setiap pernyataan tentang tata surya.",
    "Pernyataan:",
    "A. Matahari adalah pusat tata surya = B",
    "B. Bulan adalah planet = S",
    "C. Jupiter adalah planet terbesar = B",
  ],
];

const paragraph = (text: string, bold = false) =>
  `<w:p><w:r>${bold ? "<w:rPr><w:b/></w:rPr>" : ""}<w:t xml:space="preserve">${escapeXml(text)}</w:t></w:r></w:p>`;

/** Berkas `.docx` templat, siap diunduh. */
export async function createWordTemplate(): Promise<Blob> {
  const zip = new JSZip();
  zip.file(
    "[Content_Types].xml",
    `${XML_HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>`,
  );
  zip.file(
    "_rels/.rels",
    `${XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>`,
  );
  const body = [
    paragraph("Template Import Soal", true),
    ...GUIDE.map((text) => paragraph(text)),
    ...EXAMPLES.flatMap((lines, at) => [
      paragraph(""),
      paragraph(`[SOAL ${at + 1}]`, true),
      ...lines.map((text) => paragraph(text)),
    ]),
  ];
  zip.file(
    "word/document.xml",
    `${XML_HEAD}<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>${body.join("")}</w:body></w:document>`,
  );
  return zip.generateAsync({ type: "blob", mimeType: DOCX_MIME });
}
