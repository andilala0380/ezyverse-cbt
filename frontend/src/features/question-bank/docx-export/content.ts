// Isi soal Markdown → potongan dokumen Word (PRD QB-10; Q-156 opsi a). Tebal, miring, gambar, serta
// audio dan video diubah; rumus LaTeX dan markup lain ditulis apa adanya, seperti v1.6.
import { ExternalHyperlink, ImageRun, type ParagraphChild, TextRun } from "docx";

import { mediaTagsToMarkdown, parseMediaLabel } from "@/shared/lib/markdown/media";

export interface DocxImage {
  data: ArrayBuffer | Uint8Array;
  type: "png" | "jpg" | "gif";
  width: number;
  height: number;
}

/** `null` = gambarnya gagal dimuat. */
export type Images = ReadonlyMap<string, DocxImage | null>;

type Token =
  | { kind: "text"; text: string; bold?: boolean; italics?: boolean }
  | { kind: "image"; id: string; title: string; width?: number }
  | { kind: "player"; text: string };

/** Satu baris isi: `text` = teks yang akan dibaca import, tanpa tebal, miring, dan gambar. */
export interface Line {
  text: string;
  tokens: Token[];
}

const INLINE =
  /(\$\$[\s\S]+?\$\$|\$[^$\n]+?\$|!\[[^\]]*\]\(\s*<?media:[^)]*\)|\*\*[^*\n]+?\*\*|\*[^*\s][^*\n]*?\*)/g;
const MEDIA = /^!\[([^\]]*)\]\(\s*<?media:([^\s)>]+)/;
// Karakter kendali tidak sah di XML dan membuat Word menolak berkasnya.
// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\uFFFE\uFFFF]/g;

const LOST_IMAGE = "[Gambar tidak dapat dimuat]";
const LOST_COLOR = "B91C1C";
const LINK_COLOR = "1D4ED8";

function tokenOf(source: string): Token {
  const media = MEDIA.exec(source);
  if (media) {
    const [, alt = "", id = ""] = media;
    const { kind, title, width } = parseMediaLabel(alt);
    return kind === "image"
      ? { kind, id: id.toLowerCase(), title, width }
      : { kind: "player", text: source };
  }
  if (source.startsWith("**")) return { kind: "text", text: source.slice(2, -2), bold: true };
  if (source.startsWith("*")) return { kind: "text", text: source.slice(1, -1), italics: true };
  return { kind: "text", text: source };
}

function lineOf(source: string): Line {
  const tokens: Token[] = [];
  for (const [index, part] of source.split(INLINE).entries()) {
    // `split` dengan grup: posisi ganjil adalah potongan yang cocok.
    if (part) tokens.push(index % 2 ? tokenOf(part) : { kind: "text", text: part });
  }
  return { tokens, text: tokens.map((item) => (item.kind === "image" ? "" : item.text)).join("") };
}

/** Baris yang tidak kosong; setiap baris menjadi satu paragraf Word. */
export function linesOf(markdown: string): Line[] {
  return mediaTagsToMarkdown(markdown)
    .replace(CONTROL, "")
    .split(/\r?\n|\r/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map(lineOf);
}

/** Semua baris digabung menjadi satu, untuk pasangan yang harus muat di satu paragraf. */
export const singleLine = (markdown: string): Line =>
  lineOf(
    linesOf(markdown)
      .map((line) => sourceOf(line))
      .join(" "),
  );

function sourceOf({ tokens }: Line): string {
  return tokens
    .map((item) => {
      if (item.kind === "image") {
        return `![${item.title}${item.width ? `|${item.width}` : ""}](media:${item.id})`;
      }
      if (item.kind === "player") return item.text;
      return item.bold ? `**${item.text}**` : item.italics ? `*${item.text}*` : item.text;
    })
    .join("");
}

export function runsOf(
  { tokens }: Line,
  { images, link, maxWidth }: { images: Images; link: string; maxWidth: number },
): ParagraphChild[] {
  return tokens.map((item) => {
    if (item.kind === "text") {
      return new TextRun({ text: item.text, bold: item.bold, italics: item.italics });
    }
    if (item.kind === "player") {
      const label = new TextRun({ text: item.text, color: LINK_COLOR, underline: {} });
      return new ExternalHyperlink({ link, children: [label] });
    }
    const image = images.get(item.id);
    if (!image) return new TextRun({ text: LOST_IMAGE, color: LOST_COLOR });
    // Seperti v1.6: lebar dari editor, paling besar empat kali ukuran asli dan selebar halaman.
    const width = Math.round(Math.min(item.width ?? image.width, image.width * 4, maxWidth));
    const height = Math.max(1, Math.round(image.height * (width / image.width)));
    return new ImageRun({
      type: image.type,
      data: image.data,
      transformation: { width, height },
      altText: { name: item.title, title: item.title, description: item.title },
    });
  });
}
