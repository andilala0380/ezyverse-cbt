// Form soal enam tipe (PRD QB-03, QB-07; Q-126 opsi a). Yang diperiksa di sini hanya isian kosong,
// kunci, dan bobot; batas panjang, opsi kembar, dan rujukan media diperiksa server.
import { z } from "zod";

import { ApiError } from "@/shared/lib/api-client";
import { fieldErrors } from "@/shared/lib/form";

import type { Question, QuestionBody } from "./api";

export const QUESTION_TYPES = [
  "multiple_choice",
  "complex_multiple_choice",
  "true_false",
  "multiple_true_false",
  "matching",
  "essay",
] as const;
export type QuestionType = (typeof QUESTION_TYPES)[number];

export const isQuestionType = (value: unknown): value is QuestionType =>
  (QUESTION_TYPES as readonly unknown[]).includes(value);

/** Jumlah baris yang diterima server per daftar (Q-126). */
export const LIMITS = {
  options: { min: 2, max: 10 },
  statements: { min: 1, max: 20 },
  pairs: { min: 2, max: 20 },
} as const;

const WEIGHT_MAX = 9999.99;

const optionSchema = z.object({ id: z.string(), content: z.string(), is_correct: z.boolean() });

const valuesSchema = z.object({
  type: z.enum(QUESTION_TYPES),
  /** Kosong = tanpa wacana. */
  passage_id: z.string(),
  content: z.string(),
  explanation: z.string(),
  weight: z.string(),
  /** PG dan PG Kompleks. */
  options: z.array(optionSchema),
  /** Dua opsi Benar/Salah, terpisah agar isian PG tidak hilang saat tipe dicoba-coba. */
  truth: z.array(optionSchema),
  statements: z.array(
    z.object({ id: z.string(), content: z.string(), is_true: z.enum(["", "true", "false"]) }),
  ),
  pairs: z.array(z.object({ id: z.string(), left_content: z.string(), right_content: z.string() })),
});
export type QuestionValues = z.infer<typeof valuesSchema>;
export type ListField = "options" | "truth" | "statements" | "pairs";

/** Daftar isian yang dipakai satu tipe; uraian tidak punya. */
export function listOf(type: QuestionType): ListField | null {
  switch (type) {
    case "multiple_choice":
    case "complex_multiple_choice":
      return "options";
    case "true_false":
      return "truth";
    case "multiple_true_false":
      return "statements";
    case "matching":
      return "pairs";
    case "essay":
      return null;
  }
}

/** Bobot dengan koma atau titik desimal; `null` bila bukan bobot yang sah. */
export function parseWeight(value: string): number | null {
  if (!/^\d+([.,]\d{1,2})?$/.test(value.trim())) return null;
  const weight = Number(value.trim().replace(",", "."));
  return weight > 0 && weight <= WEIGHT_MAX ? weight : null;
}

export const questionSchema = valuesSchema.superRefine((values, ctx) => {
  const issue = (message: string, ...path: (string | number)[]) =>
    ctx.addIssue({ code: "custom", message, path });
  const needText = (text: string, ...path: (string | number)[]) => {
    if (!text.trim()) issue("required", ...path);
  };

  needText(values.content, "content");
  if (parseWeight(values.weight) === null) issue("invalid", "weight");
  const list = listOf(values.type);
  if (list === "options" || list === "truth") {
    values[list].forEach((option, index) => needText(option.content, list, index, "content"));
    if (!values[list].some((option) => option.is_correct)) issue("missing_key", list, "root");
  } else if (list === "statements") {
    values.statements.forEach((statement, index) => {
      needText(statement.content, "statements", index, "content");
      if (!statement.is_true) issue("required", "statements", index, "is_true");
    });
  } else if (list === "pairs") {
    values.pairs.forEach((pair, index) => {
      needText(pair.left_content, "pairs", index, "left_content");
      needText(pair.right_content, "pairs", index, "right_content");
    });
  }
});

export const emptyOption = () => ({ id: "", content: "", is_correct: false });
export const emptyStatement = () => ({ id: "", content: "", is_true: "" as const });
export const emptyPair = () => ({ id: "", left_content: "", right_content: "" });

const DEFAULT_OPTIONS = 4;
const DEFAULT_ROWS = 2;
const times = <T>(total: number, make: () => T): T[] => Array.from({ length: total }, make);

/** Soal kosong. `truth` = teks bawaan opsi Benar dan Salah. */
export function emptyQuestion(
  truth: readonly [string, string],
  keep: { type?: QuestionType; passage_id?: string; optionCount?: number } = {},
): QuestionValues {
  return {
    type: keep.type ?? "multiple_choice",
    passage_id: keep.passage_id ?? "",
    content: "",
    explanation: "",
    weight: "1",
    options: times(keep.optionCount ?? DEFAULT_OPTIONS, emptyOption),
    truth: truth.map((content) => ({ ...emptyOption(), content })),
    statements: times(DEFAULT_ROWS, emptyStatement),
    pairs: times(DEFAULT_ROWS, emptyPair),
  };
}

export function valuesOf(question: Question, truth: readonly [string, string]): QuestionValues {
  const type = isQuestionType(question.type) ? question.type : "essay";
  const values: QuestionValues = {
    ...emptyQuestion(truth, { type, passage_id: question.passage_id ?? "" }),
    content: question.content,
    explanation: question.explanation ?? "",
    weight: String(question.weight),
  };
  const options = question.options.map(({ id, content, is_correct }) => ({
    id,
    content,
    is_correct,
  }));
  if (type === "true_false") values.truth = options;
  else if (options.length) values.options = options;
  if (question.statements.length) {
    values.statements = question.statements.map(({ id, content, is_true }) => ({
      id,
      content,
      is_true: is_true ? "true" : "false",
    }));
  }
  if (question.pairs.length) {
    values.pairs = question.pairs.map(({ id, left_content, right_content }) => ({
      id,
      left_content,
      right_content,
    }));
  }
  return values;
}

/** Body `POST`/`PUT`. ID lama dikirim kembali agar jawaban siswa yang merujuknya tetap sah. */
export function questionBody(values: QuestionValues): QuestionBody {
  const list = listOf(values.type);
  const withId = <T extends { id: string }>({ id, ...rest }: T) => ({ ...rest, id: id || null });
  return {
    type: values.type,
    passage_id: values.passage_id || null,
    content: values.content,
    explanation: values.explanation.trim() ? values.explanation : null,
    weight: parseWeight(values.weight),
    options: list === "options" || list === "truth" ? values[list].map(withId) : [],
    statements:
      list === "statements"
        ? values.statements.map(({ is_true, ...rest }) => ({
            ...withId(rest),
            is_true: is_true ? is_true === "true" : null,
          }))
        : [],
    pairs: list === "pairs" ? values.pairs.map(withId) : [],
  };
}

const ROW_FIELD =
  /^(options|statements|pairs)\[(\d+)\]\.(content|is_true|left_content|right_content)$/;

/**
 * Galat server ke jalur field form. Kosong bila tidak ada yang bisa ditunjukkan di form, sehingga
 * pemanggil menampilkan pesan umum.
 */
export function serverErrors(error: unknown, type: QuestionType): { path: string; code: string }[] {
  const list = listOf(type);
  if (error instanceof ApiError && list) {
    if (error.code === "missing_answer_key") return [{ path: `${list}.root`, code: "missing_key" }];
    if (error.code === "duplicate_options") {
      return [{ path: `${list}.root`, code: "duplicate_options" }];
    }
  }
  return fieldErrors(error).flatMap(({ field, code }) => {
    if (["content", "explanation", "weight", "passage_id"].includes(field)) {
      return [{ path: field, code }];
    }
    if (!list) return [];
    const server = list === "truth" ? "options" : list;
    if (field === server) return [{ path: `${list}.root`, code }];
    const row = ROW_FIELD.exec(field);
    return row?.[1] === server ? [{ path: `${list}.${row[2]}.${row[3]}`, code }] : [];
  });
}
