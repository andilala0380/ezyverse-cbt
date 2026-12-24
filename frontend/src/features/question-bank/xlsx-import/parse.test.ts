import { describe, expect, it } from "vitest";

import { COLUMNS, parseQuestionSheet } from "./parse";
import type { SheetRow } from "./workbook";

type Values = Partial<Record<(typeof COLUMNS)[number], string>>;

/** Baris judul template diikuti baris soal mulai baris 2. */
function sheet(...questions: Values[]): SheetRow[] {
  return [
    { row: 1, cells: [...COLUMNS] },
    ...questions.map((values, index) => ({
      row: index + 2,
      cells: COLUMNS.map((column) => values[column] ?? ""),
    })),
  ];
}

describe("parseQuestionSheet", () => {
  it("memetakan keenam tipe ke body soal", () => {
    const result = parseQuestionSheet(
      sheet(
        {
          tipe: "pg",
          soal: " Ibu kota? ",
          opsi_a: "Jakarta",
          opsi_c: "Bandung",
          kunci: " a ",
          bobot: "1,5",
        },
        { tipe: "PGK", soal: "Prima?", opsi_a: "2", opsi_b: "4", opsi_c: "5", kunci: "A, C" },
        { tipe: "BS", soal: "Air mendidih 100 °C.", kunci: "B" },
        { tipe: "true_false", soal: "Langit biru.", opsi_a: "Ya", opsi_b: "Tidak" },
        { tipe: "BSM", soal: "Pernyataan.", opsi_a: "Satu", opsi_b: "Dua", kunci: "b,S" },
        { tipe: "bsm", soal: "Tanpa kunci.", opsi_a: "Satu" },
        { tipe: "JODOH", soal: "Jodohkan.", opsi_a: "Jepang = Tokyo", opsi_b: "a=b=c", kunci: "A" },
        {
          tipe: "URAIAN",
          soal: "Jelaskan.",
          opsi_a: "diabaikan",
          bobot: "5",
          pembahasan: "Rubrik",
        },
      ),
    );
    expect(result).toEqual({
      ok: true,
      questions: [
        {
          type: "multiple_choice",
          content: "Ibu kota?",
          weight: 1.5,
          options: [
            { content: "Jakarta", is_correct: true },
            { content: "Bandung", is_correct: false },
          ],
        },
        {
          type: "complex_multiple_choice",
          content: "Prima?",
          options: [
            { content: "2", is_correct: true },
            { content: "4", is_correct: false },
            { content: "5", is_correct: true },
          ],
        },
        {
          type: "true_false",
          content: "Air mendidih 100 °C.",
          options: [
            { content: "Benar", is_correct: false },
            { content: "Salah", is_correct: true },
          ],
        },
        {
          type: "true_false",
          content: "Langit biru.",
          options: [
            { content: "Ya", is_correct: false },
            { content: "Tidak", is_correct: false },
          ],
        },
        {
          type: "multiple_true_false",
          content: "Pernyataan.",
          statements: [
            { content: "Satu", is_true: true },
            { content: "Dua", is_true: false },
          ],
        },
        {
          type: "multiple_true_false",
          content: "Tanpa kunci.",
          statements: [{ content: "Satu", is_true: null }],
        },
        {
          type: "matching",
          content: "Jodohkan.",
          pairs: [
            { left_content: "Jepang", right_content: "Tokyo" },
            { left_content: "a", right_content: "b=c" },
          ],
        },
        { type: "essay", content: "Jelaskan.", explanation: "Rubrik", weight: 5 },
      ],
    });
  });

  it("judul kolom tanpa membedakan huruf, kolom lain boleh tidak ada, baris kosong dilewati", () => {
    const rows: SheetRow[] = [
      { row: 1, cells: [" Soal ", "TIPE", "Opsi_A", "kunci", "catatan"] },
      { row: 3, cells: ["Ibu kota?", "PG", "Jakarta", "A", "abaikan"] },
    ];
    expect(parseQuestionSheet(rows)).toEqual({
      ok: true,
      questions: [
        {
          type: "multiple_choice",
          content: "Ibu kota?",
          options: [{ content: "Jakarta", is_correct: true }],
        },
      ],
    });
  });

  it("melaporkan judul kolom wajib yang tidak ada", () => {
    expect(parseQuestionSheet([{ row: 2, cells: ["pertanyaan"] }])).toEqual({
      ok: false,
      errors: [
        { row: 2, number: null, field: "tipe", code: "missing_column" },
        { row: 2, number: null, field: "soal", code: "missing_column" },
      ],
    });
    expect(parseQuestionSheet([])).toMatchObject({ ok: false, errors: [{ row: 1 }, { row: 1 }] });
  });

  it("melaporkan setiap baris yang tidak bisa dipetakan dengan nomor soal", () => {
    const result = parseQuestionSheet(
      sheet(
        { tipe: "PG", soal: "Sah", opsi_a: "A", kunci: "A" },
        { tipe: "esai", soal: "?" },
        { tipe: "PG", soal: "?", opsi_a: "x", opsi_b: "y", kunci: "A,B" },
        { tipe: "PGK", soal: "?", opsi_a: "x", kunci: "C" },
        { tipe: "BS", soal: "?", kunci: "C" },
        { tipe: "BSM", soal: "?", opsi_a: "x", opsi_b: "y", kunci: "B" },
        { tipe: "BSM", soal: "?", opsi_a: "x", kunci: "Y" },
        { tipe: "JODOH", soal: "?", opsi_a: "x = y", opsi_b: "tanpa sama dengan" },
        { tipe: "JODOH", soal: "?", opsi_c: " = kanan" },
        { tipe: "URAIAN", soal: "?", bobot: "lima" },
        { tipe: "", soal: "tanpa tipe" },
      ),
    );
    expect(result).toEqual({
      ok: false,
      errors: [
        { row: 3, number: 2, field: "tipe", code: "unknown_type" },
        { row: 4, number: 3, field: "kunci", code: "invalid_key" },
        { row: 5, number: 4, field: "kunci", code: "invalid_key" },
        { row: 6, number: 5, field: "kunci", code: "invalid_key" },
        { row: 7, number: 6, field: "kunci", code: "key_count" },
        { row: 8, number: 7, field: "kunci", code: "invalid_key" },
        { row: 9, number: 8, field: "opsi_b", code: "invalid_pair" },
        { row: 10, number: 9, field: "opsi_c", code: "invalid_pair" },
        { row: 11, number: 10, field: "bobot", code: "invalid_weight" },
        { row: 12, number: 11, field: "tipe", code: "unknown_type" },
      ],
    });
  });

  it("isi yang hanya divalidasi server tetap dikirim apa adanya", () => {
    // Soal kosong, PG tanpa kunci, dan BS dengan opsi ketiga ditolak server (F1-06.1), bukan di sini.
    expect(
      parseQuestionSheet(
        sheet(
          { tipe: "PG", opsi_a: "x", opsi_b: "y" },
          { tipe: "BS", soal: "?", opsi_c: "ketiga", kunci: "C" },
        ),
      ),
    ).toEqual({
      ok: true,
      questions: [
        {
          type: "multiple_choice",
          content: "",
          options: [
            { content: "x", is_correct: false },
            { content: "y", is_correct: false },
          ],
        },
        {
          type: "true_false",
          content: "?",
          options: [
            { content: "Benar", is_correct: false },
            { content: "Salah", is_correct: false },
            { content: "ketiga", is_correct: true },
          ],
        },
      ],
    });
  });
});
