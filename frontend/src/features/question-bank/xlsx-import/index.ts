// Import Excel soal di browser (PRD QB-13, PRD 5.1; Q-137 opsi a): berkas .xlsx dibaca dan
// dipetakan ke body `POST /admin/question-packages/{id}/questions/bulk` dengan `format: "xlsx"`.
// Server memvalidasi ulang setiap soal (F1-06.1). UI import ada di F1-15.3.
import type { components } from "@/shared/types/api";

import { parseQuestionSheet, type QuestionRequest, type RowError } from "./parse";
import { readFirstSheet, type WorkbookInput } from "./workbook";

/** Body `bulk` hasil parse: `questions` selalu terisi. */
export type BulkQuestionsRequest = components["schemas"]["BulkQuestionsRequest"] & {
  questions: QuestionRequest[];
};

export type { QuestionRequest, RowError, RowErrorCode } from "./parse";
export { COLUMNS } from "./parse";
export { WorkbookError, type WorkbookErrorCode } from "./workbook";
export { createQuestionTemplate, XLSX_MIME } from "./template";

export type WorkbookImport =
  { ok: true; body: BulkQuestionsRequest } | { ok: false; errors: RowError[] };

/**
 * Membaca berkas Excel soal. Berkas yang bukan .xlsx atau tanpa lembar melempar `WorkbookError`;
 * baris yang tidak bisa dipetakan dilaporkan di `errors` dan tidak ada body yang dikirim.
 */
export async function parseQuestionWorkbook(file: WorkbookInput): Promise<WorkbookImport> {
  const parsed = parseQuestionSheet(await readFirstSheet(file));
  return parsed.ok
    ? { ok: true, body: { format: "xlsx", questions: parsed.questions } }
    : { ok: false, errors: parsed.errors };
}
