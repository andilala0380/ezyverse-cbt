// Pola pengenal format soal Word, diporting dari parser v1.6 (`docxQuestionParser.ts`; Q-155 opsi a).
// Perubahan dari v1.6 disebut di komentar masing-masing pola.
import { Rich } from "./rich";

/**
 * Penanda tak terlihat (spasi tanpa lebar) yang ditulis export di depan isi yang mirip penanda soal,
 * opsi, atau kunci, dan di depan `=` pemisah pasangan (Q-156 opsi a). Isi bertanda tidak dicocokkan
 * dengan pola apa pun; berkas tanpa penanda dibaca seperti biasa.
 */
export const LITERAL = "\u200B";

/** `[SOAL]`, `[SOAL 1]`, `=== SOAL`, `### SOAL`, `Soal 1`, `Butir Soal 1`. */
export const EXPLICIT_HEADER =
  /^\s*(?:\[\s*soal(?:\s*[:#\-.]?\s*\d+\.?)?\s*\]|={2,}\s*soal(?:\s*\d+)?\s*=*|#{2,}\s*soal(?:\s*\d+)?|-{2,}\s*soal(?:\s*\d+)?\s*-*|(?:soal(?:\s*(?:no\.?|nomor))?|butir\s*soal)\s*[:#\-.]?\s*\d+\b[.:-]?)/i;

/** `1.`, `No. 1`, `Nomor 1`; hanya dipakai bila dokumen tidak memuat penanda di atas. */
export const NUMBERED_HEADER =
  /^\s*(?:(?:soal|butir\s*soal|pertanyaan|no\.?|nomor)\s*[:#\-.]?\s*\d+\b[.:-]?|\d+\.)\s+/i;

/** Judul, petunjuk, dan ringkasan kunci bukan awal soal. */
export const NOT_A_HEADER =
  /^(?:template|petunjuk|panduan|perhatian|catatan|tata\s*cara|kunci\s*jawaban\s*[:=]?$)|Template Format Soal Resmi|Format Standar Penulisan/i;
export const FOOTER = /^(?:©|\[c\]|\(c\)|copyright)\s*GoCBT|Template Format Soal Resmi/i;

const KEY_WORDS = "(?:kunci(?:\\s*jawaban)?|jawaban(?:\\s*benar)?|kunci\\s*soal|key|ans(?:wer)?)";
const TYPE_WORDS = "(?:tipe\\s*soal|tipe|jenis\\s*soal|type|jenis)";
const LEVEL_WORDS = "(?:tingkat\\s*kesulitan|kesulitan|difficulty|level)";
const NOTE_WORDS = "(?:pembahasan|penjelasan|explanation|rubrik|kunci\\s*essay)";
const BOLD = "(?:\\*\\*)?";
const field = (words: string) => new RegExp(`^${BOLD}${words}${BOLD}\\s*[:=]\\s*`, "i");
const label = (words: string) => new RegExp(`^${BOLD}(?:${words})${BOLD}\\s*[:=]?\\s*$`, "i");

export const TYPE_FIELD = field(TYPE_WORDS);
export const LEVEL_FIELD = field(LEVEL_WORDS);
/** Ditulis export bila bobotnya bukan 1 (Q-156 opsi a); nilai lain dianggap isi soal. */
export const WEIGHT_LINE = /^bobot\s*[:=]\s*(\d+(?:[.,]\d{1,2})?)$/i;
export const KEY_FIELD = field(KEY_WORDS);
export const NOTE_FIELD = field(NOTE_WORDS);
export const STEM_FIELD = field("(?:pertanyaan|soal|stimulus)");
export const STEM_LABEL = label("pertanyaan|soal|stimulus");
export const OPTIONS_LABEL = label("pilihan\\s*jawaban|pilihan|opsi|options|pernyataan");
export const PAIRS_LABEL = label("pasangan|jodohkan");
export const SUMMARY_LABEL = /^kunci\s*jawaban\s*[:=]?$/i;

/** Keterangan yang ditulis di baris nomor soal. `\b` ditambahkan agar tidak cocok di tengah kata. */
export const INLINE_TYPE = new RegExp(`\\b${TYPE_WORDS}\\s*[:=]\\s*([a-zA-Z0-9_-]+)`, "i");
export const INLINE_LEVEL = new RegExp(`\\b${LEVEL_WORDS}\\s*[:=]\\s*[a-zA-Z0-9_-]+`, "i");
export const INLINE_NOTE = new RegExp(`\\b${NOTE_WORDS}\\s*[:=]\\s*([^\\n\\r]+)`, "i");
/** Kunci yang menempel di akhir baris, misalnya `400 m²Kunci Jawaban: C`. */
export const INLINE_KEY = new RegExp(
  `\\s*${BOLD}${KEY_WORDS}${BOLD}\\s*[:=]\\s*([a-zA-Z0-9,;\\s/-]+)$`,
  "i",
);

/** `A.`, `A)`, `(A)`, `[A]`, `A:`, `A -`. */
export const OPTION = /^\s*(?:\*\*)?(?:[([]\s*)?([A-Ea-e])(?:\s*[)\]]|[.):]|\s*-)\s*(?:\*\*)?\s*/;
/** Label F–J: v1.6 berhenti di E, sedangkan v2 menerima 10 opsi; dipakai hanya bila berurutan. */
export const LATE_OPTION = /^\s*(?:\*\*)?(?:[([]\s*)?([F-Jf-j])(?:\s*[)\]]|[.):])\s*(?:\*\*)?\s*/;
/** `A. ` milik export yang isinya bertanda; pernyataan ke-11 sampai ke-20 berlabel K sampai T. */
export const LITERAL_OPTION = new RegExp(`^\\s*([A-T])\\.\\s${LITERAL}`);
const STATEMENT = /^(?:\*\*)?(?:[([]\s*)?[A-Ja-j](?:\s*[)\]]|[.):])\s*(?:\*\*)?\s*/;

export const letter = (index: number) => String.fromCharCode(65 + index);

export type QuestionKind =
  | "multiple_choice"
  | "complex_multiple_choice"
  | "true_false"
  | "multiple_true_false"
  | "matching"
  | "essay";

/** Tulisan *Tipe Soal* → tipe. B/S Majemuk diperiksa dulu karena namanya juga memuat "benar". */
export function kindOf(raw: string): QuestionKind {
  const type = raw.toLowerCase();
  if (/majemuk|complex|matriks|matrix/.test(type) || type === "bsm") return "multiple_true_false";
  if (/multi|kompleks/.test(type) || type === "pgk") return "complex_multiple_choice";
  if (/true|false|benar/.test(type) || type === "bs") return "true_false";
  if (/match|jodoh/.test(type)) return "matching";
  if (/essay|uraian|isian|esai/.test(type)) return "essay";
  return "multiple_choice";
}

/** B/Benar/True/1 = benar, S/Salah/False/0 = salah; selain itu `null`. */
export function truth(value: string): boolean | null {
  const text = value
    .replace(/[().*]/g, "")
    .trim()
    .toUpperCase();
  if (["B", "BENAR", "TRUE", "T", "1", "YA", "Y"].includes(text)) return true;
  if (["S", "SALAH", "FALSE", "F", "0", "TIDAK"].includes(text)) return false;
  return null;
}

/** Huruf kunci: `B`, `A, C`, `(A)`, `A dan C`; `C. Vitamin A` hanya berarti C. */
export function keyLetters(key: string): string[] {
  const single = /^\s*[([]?([A-J])\s*[.)\]:]\s+\S{2,}/i.exec(key)?.[1];
  if (single) return [single.toUpperCase()];
  const tokens = key.split(/[,;/\s]+/).map((token) => token.replace(/[().]/g, "").toUpperCase());
  return [...new Set(tokens.filter((token) => /^[A-Z]$/.test(token)))];
}

/** Tulisan yang hanya bisa berarti kunci: huruf, daftar huruf, atau Benar/Salah. */
export const KEY_ONLY =
  /^(?:benar|salah|true|false|[A-JSa-js](?:\s*(?:[,;/&\s]|dan)\s*[A-JSa-js])*)\.?$/i;

/**
 * Pernyataan B/S Majemuk beserta kunci di akhir barisnya (`Pernyataan = B`). Labelnya dibuang di sini
 * bila belum dikenali sebagai opsi (`labelled`).
 */
export function statementOf(
  line: Rich,
  labelled: boolean,
): { content: Rich; correct: boolean | null } {
  const trimmed = line.trim();
  const label = labelled ? null : STATEMENT.exec(trimmed.text);
  const body = trimmed.after(label?.[0].length ?? 0);
  const equals = body.text.lastIndexOf("=");
  const correct = equals >= 0 ? truth(body.text.slice(equals + 1)) : null;
  return {
    content: correct === null ? body : body.without(equals, body.text.length).trim(),
    correct,
  };
}

/**
 * Opsi sebaris: `A. Jakarta B. Bandung`. Teks sebelum opsi pertama dikembalikan di `lead` (di v1.6
 * hilang), dan hurufnya harus menaik agar "Vitamin C. ... A." di dalam kalimat tidak terpotong.
 */
export function inlineOptions(
  line: Rich,
): { lead: Rich; options: { label: string; content: Rich }[]; key: string } | null {
  const marks = [...line.text.matchAll(/(?:\s+|\b|^)([A-Ea-e])[.):-]\s+/g)].map((match) => ({
    label: (match[1] ?? "").toUpperCase(),
    start: match.index,
    end: match.index + match[0].length,
  }));
  const [first] = marks;
  if (!first || marks.length < 2) return null;
  if (marks.some(({ label: name }, at) => at > 0 && name <= (marks[at - 1]?.label ?? ""))) {
    return null;
  }
  let key = "";
  const options = marks.map(({ label: name, end }, at) => {
    const content = line.slice(end, marks[at + 1]?.start);
    const found = INLINE_KEY.exec(content.text);
    if (!found) return { label: name, content: content.trim() };
    key = (found[1] ?? "").trim();
    return { label: name, content: content.without(found.index, content.text.length).trim() };
  });
  return { lead: line.slice(0, first.start).trim(), options, key };
}

/** Pola yang memberi arti khusus pada satu baris di dalam blok soal. */
const MEANINGFUL = [
  EXPLICIT_HEADER,
  TYPE_FIELD,
  LEVEL_FIELD,
  KEY_FIELD,
  NOTE_FIELD,
  STEM_FIELD,
  STEM_LABEL,
  OPTIONS_LABEL,
  PAIRS_LABEL,
  OPTION,
];
/** Tabel yang memuat baris seperti ini bukan tabel data. */
export const hasMeaning = (text: string) =>
  NUMBERED_HEADER.test(text) || MEANINGFUL.some((pattern) => pattern.test(text));

/** Baris isi yang tidak akan terbaca sebagai isi biasa, sehingga export memberinya penanda. */
export const needsLiteral = (text: string) =>
  text.startsWith(LITERAL) ||
  [...MEANINGFUL, FOOTER, SUMMARY_LABEL, WEIGHT_LINE, LATE_OPTION].some((pattern) =>
    pattern.test(text),
  ) ||
  inlineOptions(Rich.of(text)) !== null;
/** Sama, untuk isi di belakang label opsi. */
export const needsLiteralOption = (text: string) =>
  needsLiteral(text) || INLINE_KEY.test(text) || inlineOptions(Rich.of(`A. ${text}`)) !== null;

/** Posisi `=` pemisah pasangan: yang bertanda, atau yang pertama di luar rumus `$…$`. */
export function pairSeparator(text: string): number {
  const marked = text.indexOf(`${LITERAL}=`);
  if (marked >= 0) return marked + 1;
  return text.replace(/\$[^$]*\$/g, (math) => " ".repeat(math.length)).indexOf("=");
}

/**
 * Baris ringkasan kunci: `1. A`, `2) B, D`, `3. Salah`, atau beberapa pasang di satu baris. v1.6 hanya
 * membaca pasangan pertama dan hanya huruf A–E.
 */
export function summaryKeys(text: string): [number, string][] | null {
  const value = "benar|salah|[A-JS](?:\\s*[,&/]\\s*[A-JS])*";
  const pair = `(\\d+)\\s*[.):-]\\s*(${value})(?![A-Za-z])`;
  if (new RegExp(`^(?:${pair}[\\s,;|]*)+$`, "i").test(text)) {
    return [...text.matchAll(new RegExp(pair, "gi"))].map(([, number, key = ""]) => [
      Number(number),
      key,
    ]);
  }
  const first = /^(\d+)[.):-]\s*([A-E])[.)\s]*\(/i.exec(text);
  return first?.[2] ? [[Number(first[1]), first[2]]] : null;
}
