// Perubahan jawaban di halaman pengerjaan; bentuknya di `shared/lib/answer-value` (Q-145).
import { type AnswerValue, choicesOf, entriesOf } from "@/shared/lib/answer-value";

import type { PaperQuestion } from "../api";

/** Batas panjang uraian di server (Q-145). */
export const ESSAY_MAX = 50_000;

/** Sudah dijawab bila ada isian apa pun, juga sebagian (sama dengan v1.6). */
export function isAnswered(value: AnswerValue): boolean {
  if (value === null) return false;
  if (typeof value === "string") return value.trim() !== "";
  return (Array.isArray(value) ? value : Object.keys(value)).length > 0;
}

/** Menambah atau melepas satu opsi PG Kompleks; tanpa opsi terpilih = `null`. */
export function toggleChoice(value: AnswerValue, id: string): AnswerValue {
  const now = choicesOf(value);
  const next = now.includes(id) ? now.filter((choice) => choice !== id) : [...now, id];
  return next.length > 0 ? next : null;
}

/** Mengisi satu pernyataan atau pasangan; `undefined` mengosongkannya. */
export function setEntry<T extends boolean | number>(
  value: AnswerValue,
  id: string,
  entry: T | undefined,
): AnswerValue {
  const next = Object.entries(entriesOf<T>(value)).filter(([key]) => key !== id);
  if (entry !== undefined) next.push([id, entry]);
  return next.length > 0 ? (Object.fromEntries(next) as AnswerValue) : null;
}

/** Jawaban setelah menekan A–E, atau `undefined` bila huruf itu tidak berlaku untuk soal ini. */
export function pickByLetter(
  question: PaperQuestion,
  value: AnswerValue,
  key: string,
): AnswerValue | undefined {
  if (!/^[a-e]$/i.test(key)) return undefined;
  const option = question.options[key.toUpperCase().charCodeAt(0) - 65];
  if (!option) return undefined;
  switch (question.type) {
    case "multiple_choice":
    case "true_false":
      return option.id;
    case "complex_multiple_choice":
      return toggleChoice(value, option.id);
    default:
      return undefined;
  }
}
