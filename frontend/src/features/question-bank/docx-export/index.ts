// Export paket soal ke Word (PRD QB-10; FE §18; Q-156 opsi a). Modul ini memuat pustaka `docx`, jadi
// hanya diimpor dengan `import()` saat pengguna memilih *Export ke Word*.
import { Packer } from "docx";

import { imageIds } from "@/shared/lib/markdown/media";

import type { Passage, Question } from "../api";
import { buildDocument, type ExportSource } from "./build";
import type { DocxImage } from "./content";
import { loadImage as loadBrowserImage } from "./images";

const PARALLEL = 4;

export interface WordExport {
  name: string;
  blob: Blob;
  /** Nomor soal yang gambarnya gagal dimuat. */
  missing: number[];
}

const textsOf = (question: Question, passage: Passage | undefined) => [
  passage?.content ?? "",
  question.content,
  question.explanation ?? "",
  ...question.options.map((option) => option.content),
  ...question.statements.map((statement) => statement.content),
  ...question.pairs.flatMap((pair) => [pair.left_content, pair.right_content]),
];

export async function exportQuestions(
  source: Omit<ExportSource, "images">,
  {
    signal,
    onProgress,
    loadImage = loadBrowserImage,
  }: {
    signal: AbortSignal;
    onProgress: (done: number, total: number) => void;
    loadImage?: (url: string, signal: AbortSignal) => Promise<DocxImage | null>;
  },
): Promise<WordExport> {
  const passages = new Map(source.passages.map((passage) => [passage.id, passage]));
  const urls = new Map<string, string | undefined>();
  const used = source.questions.map((question) => {
    const passage = passages.get(question.passage_id ?? "");
    const ids = imageIds(textsOf(question, passage));
    for (const id of ids) urls.set(id, question.media[id] ?? passage?.media[id]);
    return ids;
  });

  const images = new Map<string, DocxImage | null>();
  const waiting = [...urls];
  onProgress(0, urls.size);
  const worker = async () => {
    for (let next = waiting.shift(); next; next = waiting.shift()) {
      signal.throwIfAborted();
      const [id, url] = next;
      images.set(id, url ? await loadImage(url, signal).catch(() => null) : null);
      onProgress(images.size, urls.size);
    }
  };
  await Promise.all(Array.from({ length: PARALLEL }, worker));
  signal.throwIfAborted();

  const blob = await Packer.toBlob(buildDocument({ ...source, images }));
  signal.throwIfAborted();
  return {
    name: `Soal_${source.info.code.replace(/[^\w.-]+/g, "_")}.docx`,
    blob,
    missing: used.flatMap((ids, at) => (ids.some((id) => !images.get(id)) ? [at + 1] : [])),
  };
}
