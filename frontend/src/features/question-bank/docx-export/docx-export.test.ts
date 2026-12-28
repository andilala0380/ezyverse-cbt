import JSZip from "jszip";
import { describe, expect, it, vi } from "vitest";

import type { Passage, Question } from "../api";
import { parseQuestionDocument, withMedia } from "../docx-import";
import { PNG } from "../docx-import/fixtures/docx";
import { exportQuestions } from "./index";

const IMAGE = "0193a000-0000-7000-8000-000000000001";
const AUDIO = "0193a000-0000-7000-8000-000000000002";
const URL_OF = { [IMAGE]: "/api/v1/media/gambar", [AUDIO]: "/api/v1/media/audio" };

type Parts = Partial<Pick<Question, "weight" | "explanation" | "passage_id">> & {
  options?: [string, boolean][];
  statements?: [string, boolean][];
  pairs?: [string, string][];
};
const question = (type: string, content: string, parts: Parts = {}): Question => ({
  id: "q",
  package_id: "p",
  number: 1,
  type,
  content,
  explanation: parts.explanation ?? null,
  passage_id: parts.passage_id ?? null,
  weight: parts.weight ?? 1,
  missing_key: false,
  media: URL_OF,
  options: (parts.options ?? []).map(([text, is_correct], at) => ({
    id: `o${at}`,
    content: text,
    is_correct,
  })),
  statements: (parts.statements ?? []).map(([text, is_true], at) => ({
    id: `s${at}`,
    content: text,
    is_true,
  })),
  pairs: (parts.pairs ?? []).map(([left_content, right_content], at) => ({
    id: `m${at}`,
    left_content,
    right_content,
  })),
  created_at: "",
  updated_at: "",
});

const loadImage = vi.fn(async () => ({ data: PNG, type: "png" as const, width: 40, height: 20 }));
const toWord = (
  questions: Question[],
  passages: Passage[] = [],
  load: Parameters<typeof exportQuestions>[1]["loadImage"] = loadImage,
) =>
  exportQuestions(
    {
      info: { code: "IPA-X-PSAT-001", name: "Ulangan IPA", grade: 10 },
      questions,
      passages,
      linkOf: ({ id }) => `https://sekolah.example/soal/${id}`,
      exportedAt: "Sen, 28 Des 2026 08.00",
    },
    { signal: new AbortController().signal, onProgress: () => {}, loadImage: load },
  );
const roundTrip = async (questions: Question[], passages: Passage[] = []) => {
  const { blob } = await toWord(questions, passages);
  const parsed = await parseQuestionDocument(blob);
  const ids = new Map([...parsed.images.keys()].map((path) => [path, IMAGE]));
  return { ...parsed, questions: withMedia(parsed.questions, ids) };
};

/** Yang memang berubah: baris kosong di antara baris, lebar gambar, serta tebal dan miring di opsi. */
const plain = (text: string) =>
  text
    .replace(/!\[([^\]|]*)\|\d+\]/g, "![$1]")
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .join("\n\n");
const bare = (text: string) => plain(text).replace(/\*\*?([^*]+)\*\*?/g, "$1");
const expected = (source: Question) => ({
  type: source.type,
  content: plain(source.content),
  ...(source.explanation && { explanation: plain(source.explanation) }),
  ...(source.weight !== 1 && { weight: source.weight }),
  ...(source.options.length && {
    options: source.options.map((item) => ({
      content: bare(item.content),
      is_correct: item.is_correct,
    })),
  }),
  ...(source.statements.length && {
    statements: source.statements.map((item) => ({
      content: bare(item.content),
      is_true: item.is_true,
    })),
  }),
  ...(source.pairs.length && {
    pairs: source.pairs.map((pair) => ({
      left_content: bare(pair.left_content),
      right_content: bare(pair.right_content),
    })),
  }),
});
const expectSame = async (questions: Question[]) => {
  const result = await roundTrip(questions);
  expect(result.problems).toEqual([]);
  expect(result.skipped).toEqual([]);
  expect(result.questions).toEqual(questions.map(expected));
};

/** Isi yang terbaca salah oleh import bila tidak diberi penanda (Q-156). */
const TRAPS = [
  "Perhatikan pernyataan.\nA. Air itu basah\nB. Api itu dingin\nMana yang benar?",
  "Baca teks untuk\nSoal 2 dan 3 berikut",
  "[SOAL 9]\nTipe Soal: Uraian",
  "Kunci: B\nKunci Jawaban:\nKUNCI JAWABAN\n1. A\n2. B",
  "Pembahasan: ini bagian soal\nRubrik: juga",
  "Bobot: 7\nTingkat Kesulitan: sulit",
  "Pilihan Jawaban:\nPernyataan:\nPasangan:\nPertanyaan:\nStimulus: teks",
  "Pilih A. satu B. dua C. tiga",
  "F. urutan enam\nG) urutan tujuh",
  "**Kunci:** jawaban tebal\n*Soal 3* miring",
  "Nilai $x = 2$ dan y = 3 = B\n$$\n\\frac{1}{2} = 0{,}5\n$$",
  'Harga $5 dan $6, 10$^{2}$ m, a*b*c, <b>tag</b> & "kutip"',
  "- poin satu\n- poin dua\n1. nomor satu\n2. nomor dua",
  "© GoCBT lama",
  `Lihat ![Peta|300](media:${IMAGE}) ini\n![Gambar](media:${IMAGE})`,
  `![Audio: Dialog](media:${AUDIO})\nA. dengarkan`,
];
const inline = (text: string) => text.replace(/\n/g, " ");

describe("export lalu import (PRD QB-10; kriteria F1-07.1)", () => {
  it.each(TRAPS)("isi di semua tempat: %j", async (trap) => {
    const text = inline(trap);
    await expectSame([
      question("multiple_choice", trap, {
        options: [
          ["satu", false],
          [trap, true],
        ],
        explanation: trap,
      }),
      question("complex_multiple_choice", trap, {
        options: [
          [trap, true],
          ["dua", false],
          ["tiga", true],
        ],
      }),
      question("multiple_true_false", trap, {
        statements: [
          [trap, true],
          ["biasa", false],
          [trap, false],
        ],
      }),
      question("true_false", trap, {
        options: [
          [trap, false],
          ["lain", true],
        ],
      }),
      question("essay", trap, { explanation: trap }),
    ]);
    // Pasangan selalu satu baris, sehingga rumus bertanda `$$` di beberapa baris menjadi sebaris.
    await expectSame([
      question("matching", trap, {
        pairs: [
          [text, "kanan"],
          ["kiri", text],
        ],
        explanation: trap,
      }),
    ]);
  });

  it.each([5, 50, 400])("paket %i soal", async (total) => {
    const make = [
      (n: number) =>
        question("multiple_choice", `Soal ke-${n} ![Peta](media:${IMAGE})`, {
          options: [0, 1, 2, 3].map((at) => [`pilihan ${at}`, at === n % 4]),
          explanation: `Karena ${n}`,
        }),
      (n: number) =>
        question("multiple_true_false", `Nilai pernyataan ${n}`, {
          statements: Array.from({ length: (n % 20) + 1 }, (_, at) => [
            `Pernyataan ${at}`,
            (n + at) % 3 === 0,
          ]),
        }),
      (n: number) =>
        question("complex_multiple_choice", `Pilih semua ${n}`, {
          options: Array.from({ length: 10 }, (_, at) => [`butir ${at}`, at % 3 === n % 3]),
          weight: 2.5,
        }),
      (n: number) =>
        question("true_false", `Benarkah ${n}?`, {
          options: [
            ["Benar", n % 2 === 0],
            ["Salah", n % 2 === 1],
          ],
        }),
      (n: number) =>
        question("matching", `Jodohkan ${n}`, {
          pairs: [
            [`x = ${n}`, "dua"],
            ["tiga", `y = ${n}`],
          ],
        }),
      (n: number) => question("essay", `Jelaskan ${n}`, { weight: 10 }),
    ];
    await expectSame(
      Array.from({ length: total }, (_, at) => (make[at % 6] as (n: number) => Question)(at)),
    );
  });

  it("opsi Benar/Salah dengan teks sendiri", async () => {
    await expectSame([
      question("true_false", "Setuju?", {
        options: [
          ["Tidak benar", true],
          ["Ya, benar", false],
        ],
      }),
    ]);
  });

  it("soal tanpa kunci ditulis, lalu ditolak import dengan nomornya", async () => {
    const options: [string, boolean][] = [
      ["a", false],
      ["b", false],
    ];
    const result = await roundTrip([
      question("multiple_choice", "Satu?", { options }),
      question("true_false", "Dua?", {
        options: [
          ["Benar", false],
          ["Salah", false],
        ],
      }),
    ]);
    expect(result.problems.map(({ number, code }) => [number, code])).toEqual([
      [1, "missing_key"],
      [2, "missing_key"],
    ]);
  });

  it("wacana menjadi bagian isi setiap soal yang memakainya", async () => {
    const passage = { id: "w", title: "Teks Banjir", content: "Hujan.\nA. deras", media: {} };
    const { questions } = await roundTrip(
      [question("essay", "Mengapa?", { passage_id: "w" }), question("essay", "Kapan?")],
      [passage as unknown as Passage],
    );
    expect(questions.map(({ content }) => content)).toEqual([
      "**Teks Banjir**\n\nHujan.\n\nA. deras\n\nMengapa?",
      "Kapan?",
    ]);
  });
});

describe("isi berkas", () => {
  const xml = async (blob: Blob, part: string) =>
    (await JSZip.loadAsync(await blob.arrayBuffer())).file(part)?.async("string") ?? "";

  it("audio bertautan ke halaman soal, bukan ke URL media yang kedaluwarsa", async () => {
    const { blob, name } = await toWord([question("essay", `![Audio: Dialog](media:${AUDIO})`)]);
    expect(name).toBe("Soal_IPA-X-PSAT-001.docx");
    const relations = await xml(blob, "word/_rels/document.xml.rels");
    expect(relations).toContain("https://sekolah.example/soal/q");
    expect(relations).not.toContain("/api/v1/media");
  });

  it("gambar yang sama dimuat dan disimpan sekali, dengan lebar dari editor", async () => {
    loadImage.mockClear();
    const { blob } = await toWord([
      question("essay", `![Peta|100](media:${IMAGE})`),
      question("essay", `![Peta|100](media:${IMAGE})`),
    ]);
    expect(loadImage).toHaveBeenCalledTimes(1);
    const zip = await JSZip.loadAsync(await blob.arrayBuffer());
    expect(Object.keys(zip.files).filter((path) => /media\/.+/.test(path))).toHaveLength(1);
    // 100 × 50 piksel dalam EMU.
    expect(await xml(blob, "word/document.xml")).toContain('cx="952500" cy="476250"');
  });

  it("gambar yang gagal dimuat diganti teks dan nomor soalnya dilaporkan", async () => {
    const { blob, missing } = await toWord(
      [question("essay", "Biasa"), question("essay", `Lihat ![](media:${IMAGE})`)],
      [],
      () => Promise.reject(new Error("putus")),
    );
    expect(missing).toEqual([2]);
    expect(await xml(blob, "word/document.xml")).toContain("[Gambar tidak dapat dimuat]");
  });

  it("karakter yang tidak sah di XML dibuang", async () => {
    const { questions } = await roundTrip([question("essay", "Ta\u0007bel\u0000")]);
    expect(questions[0]?.content).toBe("Tabel");
  });
});
