// Format tabel multi-kolom (v1.6 `parseTableQuestions`): satu baris tabel = satu soal, dan kolomnya
// dikenali dari judulnya. Dipakai bila format blok tidak menemukan soal.
import type { ParsedDocument } from "./blocks";
import type { Block, Cell, Table } from "./document";
import { buildQuestion, type OptionParts, snippetOf } from "./question";
import { Rich } from "./rich";
import { INLINE_KEY, kindOf, letter, OPTION } from "./rules";

const textOf = (cell: Cell | undefined) =>
  (cell ?? [])
    .map((line) => line.content.text)
    .join(" ")
    .trim();
const linesOf = (cell: Cell | undefined) =>
  (cell ?? []).map((line) => line.content.trim()).filter((content) => !content.blank);

interface Columns {
  type: number;
  key: number;
  notes: number;
  stem: number;
  /** Satu kolom per opsi. */
  options: { at: number; label: string }[];
  /** Semua opsi, pernyataan, atau pasangan di satu kolom. */
  combined: number;
}

function columnsOf(titles: readonly string[]): Columns | null {
  const find = (test: (title: string) => boolean, taken: readonly number[] = []) =>
    titles.findIndex((title, at) => !taken.includes(at) && test(title));
  const type = find((title) => /tipe|type|jenis/.test(title));
  const level = find((title) => /kesulitan|tingkat|difficulty|level/.test(title));
  const key = find(
    (title) => /kunci|key/.test(title) || (/jawaban/.test(title) && !/opsi|pilihan/.test(title)),
  );
  const notes = find((title) => /bahas|jelas|explanation|rubrik/.test(title));
  const taken = [type, level, key, notes];
  const options = titles.flatMap((title, at) => {
    if (taken.includes(at) || /kunci|soal|tanya/.test(title)) return [];
    const label =
      /^(?:opsi|pilihan|jawaban)?\s*([a-j])\b/.exec(title)?.[1] ?? /\b([a-j])$/.exec(title)?.[1];
    return label ? [{ at, label: label.toUpperCase() }] : [];
  });
  const combined = options.length
    ? -1
    : find((title) => /opsi|pilihan|option|pasangan/.test(title), taken);
  taken.push(combined, ...options.map(({ at }) => at));
  let stem = find(
    (title) =>
      /pertanyaan|question|stem|stimulus/.test(title) ||
      (/soal/.test(title) && !/tipe|jenis/.test(title)),
    taken,
  );
  if (stem === -1) stem = find((title) => !/no|#/.test(title), taken);
  return stem === -1 ? null : { type, key, notes, stem, options, combined };
}

/** Opsi di satu kolom, satu per baris; kunci boleh menempel di salah satunya. */
function combinedOptions(cell: Cell | undefined): { options: OptionParts[]; key: string } {
  let key = "";
  const options: OptionParts[] = [];
  for (const line of linesOf(cell)) {
    const found = INLINE_KEY.exec(line.text);
    if (found) key ||= (found[1] ?? "").trim();
    const content = found ? line.without(found.index, line.text.length).trim() : line;
    if (content.blank) continue;
    const match = OPTION.exec(content.text);
    options.push({
      label: match?.[1]?.toUpperCase() ?? letter(options.length),
      content: [match ? content.after(match[0].length).trim() : content],
    });
  }
  return { options, key };
}

const CLUES = /soal|tanya|tipe|opsi|pilihan|kunci|jawaban/;

function parseTable({ rows }: Table): ParsedDocument {
  const result: ParsedDocument = { questions: [], skipped: [] };
  if (rows.length < 2) return result;
  const titlesAt = (row: Cell[]) => row.map((cell) => textOf(cell).toLowerCase());
  const header = rows
    .slice(0, 3)
    .findIndex((row) => titlesAt(row).some((title) => CLUES.test(title)));
  const columns = header < 0 ? null : columnsOf(titlesAt(rows[header] ?? []));
  if (!columns) return result;

  for (const cells of rows.slice(header + 1)) {
    const stem = linesOf(cells[columns.stem]);
    if (!stem.length) {
      const text = cells.map(textOf).join(" ").trim();
      if (/\p{L}{3}/u.test(text)) result.skipped.push(snippetOf(text));
      continue;
    }
    const kind = kindOf(textOf(cells[columns.type]));
    const notes = linesOf(cells[columns.notes]);
    let key = Rich.join(linesOf(cells[columns.key]), " ");
    let options: OptionParts[] = [];
    let pairs: Rich[] = [];
    if (kind === "matching") {
      pairs = linesOf(cells[columns.combined]);
    } else if (kind === "multiple_true_false" && columns.combined >= 0) {
      options = linesOf(cells[columns.combined]).map((line) => ({ label: null, content: [line] }));
    } else if (kind === "essay") {
      if (!notes.length && key.blank) notes.push(...linesOf(cells[columns.combined]));
    } else if (columns.options.length) {
      options = columns.options.flatMap(({ at, label }) => {
        const content = linesOf(cells[at]);
        return content.length ? [{ label, content }] : [];
      });
    } else {
      const combined = combinedOptions(cells[columns.combined]);
      options = combined.options;
      if (key.blank) key = Rich.of(combined.key);
    }
    const enough = {
      multiple_choice: options.length >= 2,
      complex_multiple_choice: options.length >= 2,
      true_false: true,
      multiple_true_false: options.length > 0,
      matching: pairs.length > 0,
      essay: true,
    }[kind];
    if (enough) result.questions.push(buildQuestion({ kind, stem, options, pairs, notes, key }));
    else result.skipped.push(snippetOf(stem.map((part) => part.text).join(" ")));
  }
  return result;
}

export function parseTables(blocks: readonly Block[]): ParsedDocument {
  const parsed = blocks.flatMap((block) => ("rows" in block ? [parseTable(block)] : []));
  return {
    questions: parsed.flatMap(({ questions }) => questions),
    skipped: parsed.flatMap(({ skipped }) => skipped),
  };
}
