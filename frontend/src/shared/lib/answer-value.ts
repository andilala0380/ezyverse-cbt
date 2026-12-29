// Bentuk jawaban per tipe soal (Q-145): ID opsi, daftar ID opsi, peta pernyataan → benar/salah, peta
// kiri → indeks kanan, atau teks uraian. `null` = belum dijawab. Kunci (ADR-0027) berbentuk sama.
export type AnswerValue =
  string | string[] | Record<string, boolean> | Record<string, number> | null;

export function textOf(value: AnswerValue): string {
  return typeof value === "string" ? value : "";
}

export function choicesOf(value: AnswerValue): string[] {
  return Array.isArray(value) ? value : [];
}

export function entriesOf<T extends boolean | number>(value: AnswerValue): Record<string, T> {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, T>)
    : {};
}

/** Huruf opsi: 0 → A. */
export function letter(index: number): string {
  return String.fromCharCode(65 + index);
}
