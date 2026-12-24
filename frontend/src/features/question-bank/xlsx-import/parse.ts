// Lembar Excel soal → body `POST …/questions/bulk` (PRD QB-13; Q-137 opsi a, Q-136 opsi a).
// Hanya memetakan kolom ke body soal; validasi isi (soal kosong, opsi kembar, tanpa kunci, batas
// jumlah) tetap di server agar aturannya tidak diduplikasi.
import type { components } from "@/shared/types/api";

import type { SheetRow } from "./workbook";

export type QuestionRequest = components["schemas"]["QuestionRequest"];
type OptionRequest = components["schemas"]["QuestionOptionRequest"];
type PairRequest = components["schemas"]["QuestionPairRequest"];

/** Huruf opsi `opsi_a` … `opsi_j` (PG dan PG Kompleks maksimal 10 opsi). */
export const OPTION_LETTERS = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"] as const;

/** Judul kolom template, urut kolom. */
export const COLUMNS = [
  "tipe",
  "soal",
  ...OPTION_LETTERS.map((letter) => `opsi_${letter}`),
  "kunci",
  "bobot",
  "pembahasan",
] as const;

/** Nilai kolom `tipe` → `type` API; nilai `type` API juga diterima. */
const TYPE_ALIASES: Record<string, string> = {
  pg: "multiple_choice",
  pgk: "complex_multiple_choice",
  bs: "true_false",
  bsm: "multiple_true_false",
  jodoh: "matching",
  uraian: "essay",
};
const API_TYPES = new Set(Object.values(TYPE_ALIASES));

/**
 * Galat baris yang tidak bisa dipetakan:
 * - `missing_column`: judul kolom `tipe` atau `soal` tidak ada (baris judul);
 * - `unknown_type`: nilai `tipe` tidak dikenal;
 * - `invalid_key`: huruf kunci di luar opsi yang terisi, lebih dari satu untuk PG/BS, atau B/S
 *   tidak sah untuk B/S Majemuk;
 * - `key_count`: jumlah B/S tidak sama dengan jumlah pernyataan;
 * - `invalid_pair`: opsi Menjodohkan bukan `kiri = kanan`;
 * - `invalid_weight`: bobot bukan angka.
 */
export type RowErrorCode =
  | "missing_column"
  | "unknown_type"
  | "invalid_key"
  | "key_count"
  | "invalid_pair"
  | "invalid_weight";

/** `row` = nomor baris Excel; `number` = nomor soal (mulai 1), `null` untuk baris judul. */
export interface RowError {
  row: number;
  number: number | null;
  field: string;
  code: RowErrorCode;
}

export type ParseResult =
  { ok: true; questions: QuestionRequest[] } | { ok: false; errors: RowError[] };

interface Line {
  get(column: string): string;
  filledOptions(): { letter: string; content: string }[];
}

function line(header: Map<string, number>, cells: string[]): Line {
  const get = (column: string) => {
    const index = header.get(column);
    return index === undefined ? "" : (cells[index] ?? "").trim();
  };
  return {
    get,
    filledOptions: () =>
      OPTION_LETTERS.map((letter) => ({ letter, content: get(`opsi_${letter}`) })).filter(
        (option) => option.content !== "",
      ),
  };
}

function tokens(value: string): string[] {
  return value
    .split(",")
    .map((token) => token.trim().toLowerCase())
    .filter((token) => token !== "");
}

/** Bobot kosong → bawaan server; koma desimal diterima. `NaN` bila bukan angka. */
function weightOf(value: string): number | undefined {
  if (value === "") return undefined;
  const normalized = value.replace(",", ".");
  return /^\d+(\.\d+)?$/.test(normalized) ? Number(normalized) : Number.NaN;
}

type Mapped = { question: QuestionRequest } | { field: string; code: RowErrorCode };

/** Opsi berkunci huruf: PG dan BS tepat satu huruf bila diisi, PG Kompleks satu atau lebih. */
function keyedOptions(
  options: { letter: string; content: string }[],
  key: string,
  single: boolean,
): OptionRequest[] | null {
  const letters = tokens(key);
  const known = new Set(options.map((option) => option.letter));
  if ((single && letters.length > 1) || letters.some((letter) => !known.has(letter))) return null;
  return options.map((option) => ({
    content: option.content,
    is_correct: letters.includes(option.letter),
  }));
}

function mapRow(row: Line, type: string): Mapped {
  const key = row.get("kunci");
  const base: QuestionRequest = { type, content: row.get("soal") };
  const explanation = row.get("pembahasan");
  if (explanation !== "") base.explanation = explanation;
  const weight = weightOf(row.get("bobot"));
  if (weight !== undefined && Number.isNaN(weight)) {
    return { field: "bobot", code: "invalid_weight" };
  }
  if (weight !== undefined) base.weight = weight;

  switch (type) {
    case "multiple_choice":
    case "complex_multiple_choice": {
      const options = keyedOptions(row.filledOptions(), key, type === "multiple_choice");
      return options ? { question: { ...base, options } } : { field: "kunci", code: "invalid_key" };
    }
    case "true_false": {
      // `opsi_a`/`opsi_b` kosong → Benar/Salah. Opsi setelah `opsi_b` tetap dikirim agar server
      // menolak jumlah opsi yang salah.
      const pair = [
        { letter: "a", content: row.get("opsi_a") || "Benar" },
        { letter: "b", content: row.get("opsi_b") || "Salah" },
      ];
      const extra = row.filledOptions().filter((option) => option.letter > "b");
      const options = keyedOptions([...pair, ...extra], key, true);
      return options ? { question: { ...base, options } } : { field: "kunci", code: "invalid_key" };
    }
    case "multiple_true_false": {
      const statements = row.filledOptions();
      const answers = tokens(key);
      if (answers.some((answer) => answer !== "b" && answer !== "s")) {
        return { field: "kunci", code: "invalid_key" };
      }
      if (answers.length > 0 && answers.length !== statements.length) {
        return { field: "kunci", code: "key_count" };
      }
      return {
        question: {
          ...base,
          statements: statements.map((statement, index) => ({
            content: statement.content,
            is_true: answers.length > 0 ? answers[index] === "b" : null,
          })),
        },
      };
    }
    case "matching": {
      const pairs: PairRequest[] = [];
      for (const option of row.filledOptions()) {
        const split = option.content.indexOf("=");
        const left = split < 0 ? "" : option.content.slice(0, split).trim();
        const right = split < 0 ? "" : option.content.slice(split + 1).trim();
        if (left === "" || right === "") {
          return { field: `opsi_${option.letter}`, code: "invalid_pair" };
        }
        pairs.push({ left_content: left, right_content: right });
      }
      return { question: { ...base, pairs } };
    }
    default:
      return { question: base };
  }
}

/**
 * Baris 1 = judul kolom (huruf besar/kecil dan spasi di tepi diabaikan); setiap baris berikutnya
 * yang berisi teks adalah satu soal, nomor soal = urutannya mulai 1.
 */
export function parseQuestionSheet(rows: SheetRow[]): ParseResult {
  const [headerRow, ...dataRows] = rows;
  const header = new Map<string, number>();
  headerRow?.cells.forEach((cell, index) => {
    const name = cell.trim().toLowerCase();
    if (name !== "" && !header.has(name)) header.set(name, index);
  });
  const missing = ["tipe", "soal"].filter((column) => !header.has(column));
  if (missing.length > 0) {
    return {
      ok: false,
      errors: missing.map((field) => ({
        row: headerRow?.row ?? 1,
        number: null,
        field,
        code: "missing_column",
      })),
    };
  }

  const questions: QuestionRequest[] = [];
  const errors: RowError[] = [];
  dataRows.forEach(({ row, cells }, index) => {
    const number = index + 1;
    const values = line(header, cells);
    const raw = values.get("tipe").toLowerCase();
    const type = TYPE_ALIASES[raw] ?? (API_TYPES.has(raw) ? raw : null);
    if (!type) {
      errors.push({ row, number, field: "tipe", code: "unknown_type" });
      return;
    }
    const mapped = mapRow(values, type);
    if ("question" in mapped) {
      questions.push(mapped.question);
    } else {
      errors.push({ row, number, field: mapped.field, code: mapped.code });
    }
  });
  return errors.length > 0 ? { ok: false, errors } : { ok: true, questions };
}
