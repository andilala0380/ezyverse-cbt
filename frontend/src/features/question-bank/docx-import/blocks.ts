// Format blok (v1.6 `parseBlockQuestions`; Q-155 opsi a): setiap soal diawali `[SOAL]` atau nomornya,
// lalu ditulis ke bawah. Baris pertama yang cocok menentukan bagian soal berikutnya.
import { type Block, flatten, type Line } from "./document";
import { buildQuestion, type OptionParts, type ParsedQuestion, snippetOf } from "./question";
import { Rich } from "./rich";
import {
  EXPLICIT_HEADER,
  FOOTER,
  hasMeaning,
  INLINE_KEY,
  INLINE_LEVEL,
  INLINE_NOTE,
  INLINE_TYPE,
  inlineOptions,
  KEY_FIELD,
  KEY_ONLY,
  kindOf,
  LATE_OPTION,
  letter,
  LEVEL_FIELD,
  LITERAL,
  LITERAL_OPTION,
  NOT_A_HEADER,
  NOTE_FIELD,
  NUMBERED_HEADER,
  OPTION,
  OPTIONS_LABEL,
  PAIRS_LABEL,
  type QuestionKind,
  STEM_FIELD,
  STEM_LABEL,
  SUMMARY_LABEL,
  summaryKeys,
  TYPE_FIELD,
  WEIGHT_LINE,
} from "./rules";

export interface ParsedDocument {
  questions: ParsedQuestion[];
  /** Awal teks bagian yang tidak dikenali sebagai soal. */
  skipped: string[];
}

interface Row extends Line {
  /** Isi soal yang tidak dicocokkan dengan pola apa pun: baris tabel data, atau bertanda `LITERAL`. */
  literal?: boolean;
}

const EMPTY = new Rich();
const ESSAY = /essay|uraian|isian|esai/;
/** Paragraf pembuka sepanjang ini mungkin wacana, bukan sekadar judul. */
const LONG_PREAMBLE = 120;

function rowOf(line: Line): Row {
  const content = line.content.trim();
  if (!content.text.startsWith(LITERAL)) return line;
  return { content: content.after(LITERAL.length), list: null, literal: true };
}

/**
 * Tabel yang memuat nomor soal, opsi, atau keterangan dibaca per paragraf seperti v1.6. Tabel lain
 * adalah data soal: satu baris tabel menjadi satu baris teks dengan pemisah `|`.
 */
function rowsOf(blocks: readonly Block[]): Row[] {
  return blocks.flatMap((block): Row[] => {
    if (!("rows" in block)) return [rowOf(block)];
    const lines = flatten(block);
    const isData =
      block.rows.some((row) => row.length > 1) &&
      !lines.some((line) => line.list || hasMeaning(line.content.text.trim()));
    if (!isData) return lines.map(rowOf);
    return block.rows.map((cells) => ({
      content: Rich.join(
        cells.map((cell) =>
          Rich.join(
            cell.map((line) => line.content.trim()).filter((content) => !content.blank),
            " ",
          ),
        ),
        " | ",
      ),
      list: null,
      literal: true,
    }));
  });
}

/** Nomor yang dibuat Word ditulis sebagai teks, sehingga dikenali seperti nomor yang diketik. */
const withNumbers = (rows: readonly Row[]): Row[] =>
  rows.map((row) =>
    row.list?.number
      ? { content: Rich.join([Rich.of(`${row.list.number}. `), row.content]), list: null }
      : row,
  );

interface Summary {
  /** Nomor soal → kunci; `null` bila nomornya muncul dua kali dengan kunci berbeda. */
  keys: Map<number, string | null>;
  rest: Row[];
  skipped: string[];
}

/** Memisahkan ringkasan di akhir dokumen: judul "KUNCI JAWABAN" diikuti `1. A`, `2. B`, …. */
function takeSummary(rows: readonly Row[], isHeader: (row: Row) => boolean): Summary {
  const summary: Summary = { keys: new Map(), rest: [], skipped: [] };
  for (let at = 0; at < rows.length; at++) {
    const row = rows[at] as Row;
    if (row.literal || !SUMMARY_LABEL.test(row.content.text.trim())) {
      summary.rest.push(row);
      continue;
    }
    let end = at + 1;
    const found: [number, string][] = [];
    const other: string[] = [];
    for (; end < rows.length; end++) {
      const next = rows[end] as Row;
      const text = next.content.text.trim();
      const keys = next.literal ? null : summaryKeys(text);
      if (keys) found.push(...keys);
      else if (isHeader(next)) break;
      else if (text) other.push(text);
    }
    if (!found.length) {
      summary.rest.push(row);
      continue;
    }
    for (const [number, key] of found) {
      const known = summary.keys.get(number);
      const same = known === undefined || known?.toUpperCase() === key.toUpperCase();
      summary.keys.set(number, same ? key : null);
    }
    // Judul pendek seperti "Pilihan Ganda" di dalam ringkasan tidak perlu dilaporkan.
    summary.skipped.push(...other.filter((text) => text.length > 60).map(snippetOf));
    at = end - 1;
  }
  return summary;
}

type Section = "stem" | "options" | "pairs" | "notes";

/** Satu soal yang sedang dibaca. */
class Draft {
  readonly stem: Rich[] = [];
  readonly options: OptionParts[] = [];
  readonly pairs: Rich[] = [];
  readonly notes: Rich[] = [];
  key = EMPTY;
  type = "";
  private weight: number | undefined;
  private section: Section = "stem";
  private awaitingKey = false;

  header(content: Rich, explicit: boolean): void {
    let line = content.trim();
    const cut = (pattern: RegExp): RegExpExecArray | null => {
      const match = pattern.exec(line.text);
      if (match) line = line.without(match.index, match.index + match[0].length);
      return match;
    };
    if (explicit) {
      cut(/^\s*\(\s*contoh(?:\s*\d+)?(?::[^)]*)?\)/i);
      cut(/^\s*[:\-–]\s+/);
    }
    this.type = cut(INLINE_TYPE)?.[1]?.toLowerCase() ?? "";
    cut(INLINE_LEVEL);
    const key = INLINE_KEY.exec(line.text);
    if (key?.[1] && KEY_ONLY.test(key[1].trim())) {
      this.key = Rich.of(key[1].trim());
      line = line.without(key.index, line.text.length);
    }
    const note = INLINE_NOTE.exec(line.text);
    if (note) {
      const start = note.index + note[0].length - (note[1]?.length ?? 0);
      this.notes.push(line.slice(start).trim());
      line = line.slice(0, note.index);
    }
    const label = STEM_FIELD.exec(line.trim().text);
    line = line.trim();
    if (label) line = line.after(label[0].length);
    line = line.trim();
    // Soal, opsi, dan kunci di satu baris; tiga huruf mulai A agar kalimat biasa tidak terpotong.
    const inline = inlineOptions(line);
    if (inline && inline.options.length >= 3 && inline.options[0]?.label === "A") {
      line = inline.lead;
      this.addOptions(inline);
    }
    if (!line.blank) this.stem.push(line);
  }

  private addOptions({ options, key }: NonNullable<ReturnType<typeof inlineOptions>>): void {
    this.section = "options";
    this.options.push(...options.map(({ label, content }) => ({ label, content: [content] })));
    if (key && this.key.blank) this.key = Rich.of(key);
  }

  add(row: Row): void {
    const line = row.content.trim();
    const { text } = line;
    if (line.blank) return;
    if (row.literal) {
      this.awaitingKey = false;
      return this.append(line, true);
    }
    if (FOOTER.test(text)) return;
    const valueOf = (pattern: RegExp): Rich | null => {
      const match = pattern.exec(text);
      return match ? line.after(match[0].length).trim() : null;
    };

    if (this.awaitingKey) {
      this.awaitingKey = false;
      if (KEY_ONLY.test(text)) {
        this.key = line;
        return;
      }
    }
    const type = valueOf(TYPE_FIELD);
    if (type) {
      this.type = type.text.toLowerCase();
      return;
    }
    // v2 tidak punya kolom tingkat kesulitan (Q-155 opsi a).
    if (LEVEL_FIELD.test(text)) return;
    // "Bobot: 5" di dalam pembahasan adalah bagian rubrik.
    const weight = this.section === "notes" ? null : WEIGHT_LINE.exec(text)?.[1];
    if (weight) {
      this.weight = Number(weight.replace(",", "."));
      return;
    }
    const key = valueOf(KEY_FIELD);
    if (key) {
      this.key = key;
      this.awaitingKey = key.blank;
      return;
    }
    const note = valueOf(NOTE_FIELD);
    if (note) {
      this.section = "notes";
      if (!note.blank) this.notes.push(note);
      return;
    }
    if (STEM_LABEL.test(text)) {
      this.section = "stem";
      return;
    }
    const stem = valueOf(STEM_FIELD);
    if (stem) {
      this.section = "stem";
      this.stem.push(stem);
      return;
    }
    if (OPTIONS_LABEL.test(text)) {
      this.section = "options";
      return;
    }
    if (PAIRS_LABEL.test(text)) {
      this.section = "pairs";
      return;
    }
    // Pembahasan dan soal uraian dapat memuat "a. ..." atau daftar; v1.6 membacanya sebagai opsi.
    const isText = this.section === "notes" || ESSAY.test(this.type);
    if (isText || !this.option(line, row)) this.append(line);
  }

  private option(line: Rich, row: Row): boolean {
    if (line.text.includes("=") && (this.section === "pairs" || /match|jodoh/.test(this.type))) {
      this.pairs.push(line.after(OPTION.exec(line.text)?.[0].length ?? 0));
      return true;
    }
    const literal = LITERAL_OPTION.exec(line.text);
    if (literal) {
      this.section = "options";
      const content = [line.after(literal[0].length).trim()];
      this.options.push({ label: literal[1] ?? "", content, literal: true });
      return true;
    }
    const inline = inlineOptions(line);
    if (inline) {
      if (!inline.lead.blank) this.append(inline.lead);
      this.addOptions(inline);
      return true;
    }
    const late = LATE_OPTION.exec(line.text);
    const isNext =
      this.section === "options" && late?.[1]?.toUpperCase() === letter(this.options.length);
    const match = OPTION.exec(line.text) ?? (isNext ? late : null);
    if (match) {
      this.section = "options";
      let content = line.after(match[0].length);
      const key = INLINE_KEY.exec(content.text);
      if (key) {
        if (this.key.blank) this.key = Rich.of((key[1] ?? "").trim());
        content = content.without(key.index, content.text.length);
      }
      this.options.push({ label: (match[1] ?? "").toUpperCase(), content: [content.trim()] });
      return true;
    }
    if (row.list && this.section !== "pairs") {
      this.section = "options";
      this.options.push({ label: letter(this.options.length), content: [line] });
      return true;
    }
    return false;
  }

  private append(line: Rich, literal = false): void {
    const last = this.options.at(-1);
    if (this.section === "stem") this.stem.push(line);
    else if (this.section === "pairs") this.pairs.push(line);
    else if (this.section === "notes") this.notes.push(line);
    // Gambar atau paragraf di bawah "A. ..." adalah lanjutan opsi itu; v1.6 membuatnya opsi baru
    // sehingga huruf kunci sesudahnya bergeser.
    else if (last?.label && (literal || !/=\s*[BS]\s*$/i.test(line.text))) last.content.push(line);
    else this.options.push({ label: null, content: [line] });
  }

  private kind(): QuestionKind {
    if (this.type) return kindOf(this.type);
    const { options } = this;
    const says = (pattern: RegExp) =>
      options.some(({ content }) => content.some((part) => pattern.test(part.text)));
    if (this.pairs.length) return "matching";
    if (options.length === 2 && says(/benar|true/i) && says(/salah|false/i)) return "true_false";
    if (options.length >= 2 && /^[A-J](?:\s*,\s*[A-J])+$/i.test(this.key.text.trim())) {
      return "complex_multiple_choice";
    }
    return options.length ? "multiple_choice" : "essay";
  }

  /** `null` bila bagian ini bukan soal menurut aturan v1.6. */
  build(): ParsedQuestion | null {
    const kind = this.kind();
    const enough = {
      multiple_choice: this.options.length >= 2,
      complex_multiple_choice: this.options.length >= 2,
      true_false: true,
      multiple_true_false: this.options.length > 0,
      matching: this.pairs.length > 0,
      essay: ESSAY.test(this.type) || this.notes.length > 0 || !this.key.blank,
    }[kind];
    if (!this.stem.length || !enough) return null;
    const { options, notes, key } = this;
    // Tipe Uraian dapat baru tertulis setelah "a. ..."; sub-soalnya kembali menjadi bagian soal.
    const extra =
      kind === "essay"
        ? options.flatMap(({ label, content: [first = EMPTY, ...rest] }) => [
            label ? Rich.join([Rich.of(`${label.toLowerCase()}. `), first]) : first,
            ...rest,
          ])
        : [];
    const stem = [...this.stem, ...extra];
    // Baris berlabel tanpa "=" tetap disertakan agar dilaporkan, tidak hilang.
    const pairs = [...this.pairs, ...options.flatMap(({ content }) => content)];
    return buildQuestion({ kind, stem, options, pairs, notes, key, weight: this.weight });
  }
}

function parseRows(rows: readonly Row[]): ParsedDocument {
  const explicit = rows.some(
    (row) => !row.literal && EXPLICIT_HEADER.test(row.content.text.trim()),
  );
  const pattern = explicit ? EXPLICIT_HEADER : NUMBERED_HEADER;
  const isHeader = (row: Row) => {
    const text = row.content.text.trim();
    return !row.literal && !NOT_A_HEADER.test(text) && pattern.test(text);
  };
  const { keys, rest, skipped } = takeSummary(rows, isHeader);

  const starts = rest.flatMap((row, at) => (isHeader(row) ? [at] : []));
  const first = starts[0];
  if (first === undefined) return { questions: [], skipped };
  const preamble = rest.slice(0, first).map((row) => row.content.text.trim());
  if (!preamble.some((text) => /petunjuk|template|panduan|tata\s*cara/i.test(text))) {
    skipped.unshift(...preamble.filter((text) => text.length > LONG_PREAMBLE).map(snippetOf));
  }

  const drafts = starts.map((start, at) => {
    const [head, ...body] = rest.slice(start, starts[at + 1]);
    const line = (head as Row).content.trim();
    const marker = pattern.exec(line.text)?.[0] ?? "";
    const draft = new Draft();
    draft.header(line.after(marker.length), explicit);
    for (const row of body) draft.add(row);
    const text = [line, ...body.map((row) => row.content)].map((part) => part.text).join(" ");
    return { draft, text, number: Number(/\d+/.exec(marker)?.[0] ?? Number.NaN) };
  });

  // Kunci ringkasan dicocokkan dengan nomor yang tertulis; bila nomornya berulang atau tidak ada,
  // dengan urutan soal seperti v1.6.
  const real = drafts.filter(({ draft }) => draft.build() !== null);
  const numbers = new Set(real.map(({ number }) => number));
  const written = numbers.size === real.length && !numbers.has(Number.NaN);
  real.forEach(({ draft, number }, at) => {
    const key = keys.get(written ? number : at + 1);
    if (key && draft.key.blank) draft.key = Rich.of(key);
  });

  const questions: ParsedQuestion[] = [];
  for (const { draft, text } of drafts) {
    const parsed = draft.build();
    if (parsed) questions.push(parsed);
    else if (text.trim()) skipped.push(snippetOf(text));
  }
  return { questions, skipped };
}

/** Nomor otomatis Word hanya dipakai bila `numbered`, yaitu bila aturan v1.6 tidak menemukan soal. */
export function parseBlocks(blocks: readonly Block[], numbered = false): ParsedDocument {
  const rows = rowsOf(blocks);
  return parseRows(numbered ? withNumbers(rows) : rows);
}
