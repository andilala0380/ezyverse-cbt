// Penyuntingan teks Markdown untuk toolbar editor soal (PRD QB-04). Semua fungsi murni: teks dan
// pilihan masuk, teks dan pilihan baru keluar.
import { type MediaKind, parseMediaLabel } from "@/shared/lib/markdown/media";

/** Teks beserta pilihan kursor di dalamnya. */
export interface Selected {
  text: string;
  start: number;
  end: number;
}

/** Mengganti pilihan dengan `insert`; kursor berada setelahnya. */
export function insertText({ text, start, end }: Selected, insert: string): Selected {
  const at = start + insert.length;
  return { text: text.slice(0, start) + insert + text.slice(end), start: at, end: at };
}

/**
 * Mengapit pilihan, misalnya dengan `**`. Spasi di tepi pilihan tetap di luar, karena `** tebal **`
 * bukan penanda tebal di Markdown.
 */
export function wrapSelection({ text, start, end }: Selected, mark: string): Selected {
  const chosen = text.slice(start, end);
  const inner = chosen.trim();
  const from = inner ? start + chosen.indexOf(inner) : start;
  const to = from + inner.length;
  return {
    text: text.slice(0, from) + mark + inner + mark + text.slice(inner ? to : end),
    start: from + mark.length,
    end: to + mark.length,
  };
}

/** Menambah awalan ke setiap baris yang tersentuh pilihan; `prefix` menerima urutan baris. */
export function prefixLines(
  { text, start, end }: Selected,
  prefix: (index: number) => string,
): Selected {
  const from = text.lastIndexOf("\n", start - 1) + 1;
  const newline = text.indexOf("\n", end);
  const to = newline === -1 ? text.length : newline;
  const lines = text
    .slice(from, to)
    .split("\n")
    .map((line, index) => prefix(index) + line);
  const block = lines.join("\n");
  const added = block.length - (to - from);
  return {
    text: text.slice(0, from) + block + text.slice(to),
    start: start + (lines.length === 1 ? added : prefix(0).length),
    end: end + added,
  };
}

/** Rumus sebaris `$…$`, atau di baris sendiri `$$…$$`. Tanda `$` di tepi rumus dibuang. */
export function formulaMarkdown(formula: string, block: boolean): string {
  const body = formula
    .trim()
    .replace(/^\$+|\$+$/g, "")
    .trim();
  return block ? `\n\n$$\n${body}\n$$\n\n` : `$${body}$`;
}

/** Lebar gambar yang boleh dipilih, dalam piksel (v1.6). */
export const IMAGE_WIDTH_MIN = 50;
export const IMAGE_WIDTH_MAX = 1200;
export const IMAGE_WIDTH_PRESETS = [200, 400, 600] as const;
export const IMAGE_WIDTH_DEFAULT = 400;

/** Teks alternatif aman ditulis di dalam `![…]`: tanpa kurung siku, `|`, dan baris baru. */
const cleanLabel = (title: string) => title.replace(/[[\]|\\\r\n]+/g, " ").trim();

export function mediaMarkdown(
  kind: MediaKind,
  id: string,
  title: string,
  width: number | null = null,
): string {
  const label = cleanLabel(title);
  if (kind !== "image") {
    const name = kind === "audio" ? "Audio" : "Video";
    return `![${label ? `${name}: ${label}` : name}](media:${id})`;
  }
  // Awalan "Audio:" atau "Video:" akan membuat gambar dibaca sebagai pemutar.
  const alt = parseMediaLabel(label).kind === "image" ? label : label.replace(":", " -");
  const safe = parseMediaLabel(alt).kind === "image" ? alt : `${alt}.`;
  return `![${width ? `${safe}|${width}` : safe}](media:${id})`;
}

/** Satu gambar di teks dan letaknya. */
export interface ImageRef {
  id: string;
  title: string;
  width: number | null;
  start: number;
  end: number;
}

/** Gambar `media:{id}` di teks menurut urutan kemunculannya. */
export function listImages(text: string): ImageRef[] {
  return [...text.matchAll(/!\[([^\]]*)\]\(media:([^\s)]+)\)/g)].flatMap((match) => {
    const [whole, alt, id = ""] = match;
    const { kind, title, width } = parseMediaLabel(alt);
    if (kind !== "image") return [];
    return [
      { id, title, width: width ?? null, start: match.index, end: match.index + whole.length },
    ];
  });
}

/**
 * Cuplikan untuk daftar soal: gambar, audio, dan video diganti namanya, agar satu halaman daftar
 * tidak memuat semua media.
 */
export function withoutMedia(text: string, label: (kind: MediaKind) => string): string {
  return text.replace(/!\[([^\]]*)\]\([^)]*\)/g, (_whole, alt: string) => {
    const { kind, title } = parseMediaLabel(alt);
    return title && title !== label(kind) ? `[${label(kind)}: ${title}]` : `[${label(kind)}]`;
  });
}
