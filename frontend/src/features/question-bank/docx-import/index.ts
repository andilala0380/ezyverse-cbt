// Import soal dari Word (PRD QB-08; FE §18; Q-155 opsi a): `.docx` dibaca dan diperiksa di browser,
// gambarnya diunggah lewat `POST /admin/media`, lalu soalnya dikirim sebagai JSON. Batas jumlah,
// opsi kembar, dan validasi akhir tetap di server.
import { parseBlocks } from "./blocks";
import { readDocument, type WordDocument } from "./document";
import type { ProblemCode, QuestionRequest } from "./question";
import { replaceImages } from "./rich";
import { parseTables } from "./table";

export { DocxError } from "./document";
export type { ProblemCode, QuestionRequest } from "./question";
export { ImageUploadError, uploadImages } from "./upload";
export { createWordTemplate, DOCX_MIME } from "./template";

/** Masalah satu soal; `number` = nomor soal di antara yang terbaca, mulai 1. */
export interface QuestionProblem {
  number: number;
  snippet: string;
  code: ProblemCode;
}

export interface DocxImport {
  questions: QuestionRequest[];
  problems: QuestionProblem[];
  /** Awal teks bagian yang tidak dikenali sebagai soal. */
  skipped: string[];
  /** Gambar yang dipakai soal, satu per berkas di dalam dokumen; kuncinya untuk `withMedia`. */
  images: Map<string, DocxImage>;
}

export interface DocxImage {
  file: File;
  /** Soal pertama yang memakai gambar ini. */
  number: number;
}

/** Soal dengan gambar yang sudah merujuk ID media hasil unggah (`ids`: kunci `images` → ID). */
export function withMedia(
  questions: readonly QuestionRequest[],
  ids: ReadonlyMap<string, string>,
): QuestionRequest[] {
  const replace = (text = "") => replaceImages(text, ids);
  return questions.map((question) => ({
    ...question,
    content: replace(question.content),
    ...(question.explanation ? { explanation: replace(question.explanation) } : {}),
    ...(question.options && {
      options: question.options.map((item) => ({ ...item, content: replace(item.content) })),
    }),
    ...(question.statements && {
      statements: question.statements.map((item) => ({ ...item, content: replace(item.content) })),
    }),
    ...(question.pairs && {
      pairs: question.pairs.map((pair) => ({
        ...pair,
        left_content: replace(pair.left_content),
        right_content: replace(pair.right_content),
      })),
    }),
  }));
}

const MAGIC: { type: string; extension: string; test: (bytes: Uint8Array) => boolean }[] = [
  { type: "image/png", extension: "png", test: (b) => b[0] === 0x89 && ascii(b, 1, 4) === "PNG" },
  { type: "image/jpeg", extension: "jpg", test: (b) => b[0] === 0xff && b[1] === 0xd8 },
  { type: "image/gif", extension: "gif", test: (b) => ascii(b, 0, 4) === "GIF8" },
  {
    type: "image/webp",
    extension: "webp",
    test: (b) => ascii(b, 0, 4) === "RIFF" && ascii(b, 8, 12) === "WEBP",
  },
];
const ascii = (bytes: Uint8Array, start: number, end: number) =>
  String.fromCharCode(...bytes.subarray(start, end));

/** Aturan v1.6 lebih dulu: format blok, lalu tabel; nomor otomatis Word dicoba terakhir. */
function parse({ blocks }: WordDocument) {
  const typed = parseBlocks(blocks);
  if (typed.questions.length) return typed;
  const table = parseTables(blocks);
  if (table.questions.length) return table;
  const numbered = parseBlocks(blocks, true);
  return numbered.questions.length ? numbered : typed;
}

export async function parseQuestionDocument(
  data: ArrayBuffer | Uint8Array | Blob,
): Promise<DocxImport> {
  const document = await readDocument(data);
  const { questions, skipped } = parse(document);
  const images = new Map<string, DocxImage>();
  const unsupported = new Set<string>();
  const used = new Map<string, number>();
  questions.forEach((question, at) => {
    for (const { path } of question.images) {
      if (path !== null && !used.has(path)) used.set(path, at + 1);
    }
  });
  for (const [path, number] of used) {
    const bytes = await document.image(path);
    const format = bytes && MAGIC.find(({ test }) => test(bytes));
    if (!format) {
      unsupported.add(path);
      continue;
    }
    const name = (path.split("/").at(-1) ?? path).replace(/\.\w+$/, "");
    const file = new File([bytes], `${name}.${format.extension}`, { type: format.type });
    images.set(path, { file, number });
  }
  return {
    questions: questions.map(({ question }) => question),
    problems: questions.flatMap((parsed, at) => {
      const codes = new Set(parsed.problems);
      if (parsed.images.some(({ path }) => path !== null && unsupported.has(path))) {
        codes.add("unsupported_image");
      }
      return [...codes].map((code) => ({ number: at + 1, snippet: parsed.snippet, code }));
    }),
    skipped,
    images,
  };
}
