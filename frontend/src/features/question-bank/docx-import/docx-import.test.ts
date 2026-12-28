import { describe, expect, it } from "vitest";

import { CORPUS, IMAGES } from "./fixtures/corpus";
import { bold, docx, EQUATION, image, item, p, PNG, sub, sup, table } from "./fixtures/docx";
import v16 from "./fixtures/v16-results.json";
import {
  createWordTemplate,
  DocxError,
  parseQuestionDocument,
  type QuestionRequest,
  withMedia,
} from "./index";

/** Bentuk ringkas yang sama dengan `v16-results.json`. */
const compact = (question: QuestionRequest) => {
  const text = (value = "") => value.replace(/\(media:[^)]*\)/g, "(gambar)");
  return {
    type: question.type,
    content: text(question.content),
    ...(question.explanation && { explanation: text(question.explanation) }),
    ...(question.options && {
      options: question.options.map((item) => [text(item.content), item.is_correct]),
    }),
    ...(question.statements && {
      statements: question.statements.map((item) => [text(item.content), item.is_true]),
    }),
    ...(question.pairs && {
      pairs: question.pairs.map((pair) => [pair.left_content, pair.right_content]),
    }),
  };
};

describe("sama dengan parser v1.6 (kriteria F1-06.2)", () => {
  it.each(Object.entries(CORPUS))("%s", async (name, body) => {
    const { questions, problems, skipped } = await parseQuestionDocument(await docx(body, IMAGES));
    expect(questions.map(compact)).toEqual(v16[name as keyof typeof v16]);
    expect(skipped).toEqual([]);
    expect(problems.filter(({ code }) => code !== "missing_key")).toEqual([]);
  });
});

const lines = (text: string) =>
  text
    .trim()
    .split("\n")
    .map((line) => p(line.trim()));
type Images = Parameters<typeof docx>[1];
const parse = async (body: string[] | string, images?: Images) =>
  parseQuestionDocument(await docx(typeof body === "string" ? lines(body) : body, images));
const one = async (body: string[] | string, images?: Images) => {
  const result = await parse(body, images);
  expect(result.questions).toHaveLength(1);
  return { ...compact(result.questions[0] as QuestionRequest), ...{ result } };
};
const codes = (result: { problems: { number: number; code: string }[] }) =>
  result.problems.map(({ number, code }) => [number, code]);

describe("kunci tidak ditebak (Q-155 opsi a)", () => {
  it("tanpa kunci, kunci tidak cocok, dan kunci ganda disebut nomor soalnya", async () => {
    const result = await parse(`
      1. Satu?
      A. a
      B. b
      2. Dua?
      A. a
      B. b
      Kunci: D
      3. Tiga?
      Tipe Soal: PG
      A. a
      B. b
      Kunci: A, B
      4. Empat.
      Tipe Soal: BS
      5. Lima.
      Tipe Soal: BSM
      Pernyataan:
      A. Benar begitu
      B. Salah begitu = S
    `);
    expect(codes(result)).toEqual([
      [1, "missing_key"],
      [2, "invalid_key"],
      [3, "many_keys"],
      [4, "missing_key"],
      [5, "missing_key"],
    ]);
    expect(result.problems[0]?.snippet).toBe("Satu?");
  });

  it.each([
    ["A. Benar", "B. Salah", "B", false],
    ["A. Benar", "B. Salah", "A", true],
    ["A. Salah", "B. Benar", "B", true],
  ])("huruf kunci merujuk opsi yang tertulis: %s / %s, kunci %s", async (a, b, key, correct) => {
    const { options } = await one(["1. Bumi datar.", a, b, `Kunci: ${key}`].map((line) => p(line)));
    expect(options).toEqual([
      ["Benar", correct],
      ["Salah", !correct],
    ]);
  });

  it.each([
    ["B", true],
    ["S", false],
    ["Benar", true],
    ["Salah", false],
  ])("tanpa opsi, kunci %s", async (key, correct) => {
    const { options, result } = await one(`[SOAL]\nTipe Soal: BS\nBumi bulat.\nKunci: ${key}`);
    expect(options?.[0]).toEqual(["Benar", correct]);
    expect(result.problems).toEqual([]);
  });

  it("ringkasan kunci di akhir dokumen dipasangkan dengan nomor soal dan tidak menjadi opsi", async () => {
    const result = await parse(`
      1. Satu?
      A. a
      B. b
      2. Dua?
      A. a
      B. b
      C. c
      KUNCI JAWABAN
      1. B  2. A, C
    `);
    expect(result.questions.map(compact)).toEqual([
      {
        type: "multiple_choice",
        content: "Satu?",
        options: [
          ["a", false],
          ["b", true],
        ],
      },
      {
        type: "complex_multiple_choice",
        content: "Dua?",
        options: [
          ["a", true],
          ["b", false],
          ["c", true],
        ],
      },
    ]);
    expect(result.problems).toEqual([]);
  });

  it("nomor ringkasan yang muncul dua kali dengan kunci berbeda tidak dipakai", async () => {
    const result = await parse("1. Satu?\nA. a\nB. b\nKUNCI JAWABAN\n1. A\n1. B");
    expect(codes(result)).toEqual([[1, "missing_key"]]);
  });
});

describe("isi soal tidak hilang (Q-155 opsi a)", () => {
  const files = { r1: { name: "a.png", bytes: PNG }, r2: { name: "b.png", bytes: PNG } };

  it("gambar di baris nomor dan di opsi", async () => {
    const result = await parse(
      [
        p("1. Perhatikan ", image("r1", "Peta")),
        p("A. ", image("r2")),
        p("B. teks"),
        p(image("r2")),
        p("Kunci: A"),
      ],
      files,
    );
    expect(result.problems).toEqual([]);
    expect(
      [...result.images.values()].map(({ file, number }) => [file.name, file.type, number]),
    ).toEqual([
      ["a.png", "image/png", 1],
      ["b.png", "image/png", 1],
    ]);
    const ids = new Map([...result.images.keys()].map((path, at) => [path, `id-${at}`]));
    const [question] = withMedia(result.questions, ids);
    expect(question?.content).toContain("![Peta](media:id-0)");
    expect(question?.options?.[0]?.content).toContain("(media:id-1)");
    // Gambar di bawah "B. teks" adalah bagian opsi B, bukan opsi ketiga.
    expect(question?.options).toHaveLength(2);
    expect(question?.options?.[1]?.content).toMatch(/^teks\n\n!\[.*\]\(media:id-1\)$/);
  });

  it("gambar mengambang yang jangkarnya di depan nomor, huruf opsi, atau pernyataan", async () => {
    const result = await parse(
      [
        p(image("r1"), "1. Satu?"),
        p(image("r2"), "A. a"),
        p("B. b"),
        p("Kunci: A"),
        p("2. Dua?"),
        p("Tipe Soal: BSM"),
        p("Pernyataan:"),
        p(image("r1"), "A. c = B ", image("r2")),
      ],
      files,
    );
    const [first, second] = result.questions;
    expect(first?.content).toMatch(/a\.png\)\s*Satu\?$/);
    expect(first?.options?.[0]?.content).toMatch(/b\.png\)\s*a$/);
    expect(second?.statements?.[0]?.content).toMatch(/a\.png\)\s*c\s*!\[.*b\.png\)$/);
    expect(second?.statements?.[0]?.is_true).toBe(true);
  });

  it("pangkat dan indeks menjadi LaTeX", async () => {
    const { content, options } = await one([
      p("1. Hasil 10", sup("2"), " adalah"),
      p("A. H", sub("2"), "O"),
      p("B. 100"),
      p("Kunci: B"),
    ]);
    expect(content).toBe("Hasil 10$^{2}$ adalah");
    expect(options?.[0]).toEqual(["H$_{2}$O", false]);
  });

  it("kata di dalam kalimat soal tidak dibuang", async () => {
    const { content } = await one("[SOAL] Soal dua orang ini tentang apa?\nA. a\nB. b\nKunci: A");
    expect(content).toBe("Soal dua orang ini tentang apa?");
  });

  it("opsi F sampai J", async () => {
    const options = [..."ABCDEFGHIJ"].map((label, at) => `${label}. ${at}`);
    const parsed = await one(`1. Sepuluh?\n${options.join("\n")}\nKunci: J`);
    expect(parsed.options).toHaveLength(10);
    expect(parsed.options?.[9]).toEqual(["9", true]);
  });

  it("tabel data di dalam soal: satu baris tabel satu baris teks", async () => {
    const { content } = await one([
      p("1. Perhatikan tabel."),
      table(["Kota", "Suhu"], ["Medan", "30"]),
      p("Kota terpanas?"),
      p("A. Medan"),
      p("B. Tidak ada"),
      p("Kunci: A"),
    ]);
    expect(content).toBe("Perhatikan tabel.\n\nKota | Suhu\n\nMedan | 30\n\nKota terpanas?");
  });

  it("daftar di pembahasan tetap pembahasan", async () => {
    const parsed = await one(
      "1. Satu?\nA. a\nB. b\nKunci: A\nPembahasan: Karena\nA. begini\nB. begitu",
    );
    expect(parsed.options).toHaveLength(2);
    expect(parsed.explanation).toBe("Karena\n\nA. begini\n\nB. begitu");
  });

  it("sub-soal uraian tetap bagian soal", async () => {
    const parsed = await one("1. Jelaskan:\na. hujan\nb. angin\nTipe Soal: Uraian");
    expect(parsed).toMatchObject({ type: "essay", content: "Jelaskan:\n\na. hujan\n\nb. angin" });
  });

  it("jawaban yang ditebalkan guru tidak ikut tersimpan di opsi", async () => {
    const { options } = await one([p("1. Satu?"), p("A. a"), p("B. ", bold("b")), p("Kunci: B")]);
    expect(options?.[1]).toEqual(["b", true]);
  });
});

describe("yang harus diperbaiki atau diputuskan guru (Q-155 opsi a)", () => {
  it("rumus Word dan jenis gambar yang ditolak server disebut nomor soalnya", async () => {
    const result = await parse(
      [
        p("1. Hitung ", EQUATION),
        ...lines("A. a\nB. b\nKunci: A"),
        p("2. Lihat ", image("r1")),
        ...lines("A. a\nB. b\nKunci: A"),
      ],
      { r1: { name: "a.emf", bytes: new Uint8Array([1, 0, 0, 0]) } },
    );
    expect(codes(result)).toEqual([
      [1, "equation"],
      [2, "unsupported_image"],
    ]);
    expect(result.images.size).toBe(0);
  });

  it("bagian yang bukan soal dilaporkan dengan cuplikan", async () => {
    const result = await parse("1. Satu?\nA. a\nB. b\nKunci: A\n2. Hanya satu opsi\nA. a");
    expect(result.questions).toHaveLength(1);
    expect(result.skipped).toEqual(["2. Hanya satu opsi A. a"]);
  });

  it("wacana panjang sebelum soal pertama dilaporkan, judul tidak", async () => {
    const story = "Pada suatu hari ".repeat(10);
    const result = await parse(["Ulangan IPA", story, "1. Satu?", "A. a", "B. b"].map((x) => p(x)));
    expect(result.skipped).toEqual([expect.stringMatching(/^Pada suatu hari/)]);
  });
});

describe("nomor otomatis Word (Q-155 opsi a)", () => {
  it("dipakai bila tidak ada soal lain yang dikenali", async () => {
    const result = await parse([
      item(1, "Satu?"),
      item(2, "a"),
      item(2, "b"),
      p("Kunci: B"),
      item(1, "Dua?"),
      item(2, "c"),
      item(2, "d"),
      p("Kunci: A"),
    ]);
    expect(result.questions.map(compact)).toEqual([
      {
        type: "multiple_choice",
        content: "Satu?",
        options: [
          ["a", false],
          ["b", true],
        ],
      },
      {
        type: "multiple_choice",
        content: "Dua?",
        options: [
          ["c", true],
          ["d", false],
        ],
      },
    ]);
  });
});

describe("berkas", () => {
  it("templat terbaca kembali: satu soal per tipe tanpa masalah", async () => {
    const template = await createWordTemplate();
    const { questions, problems, skipped } = await parseQuestionDocument(template);
    expect(questions.map(({ type }) => type)).toEqual([
      "multiple_choice",
      "complex_multiple_choice",
      "true_false",
      "matching",
      "essay",
      "multiple_true_false",
    ]);
    expect([problems, skipped]).toEqual([[], []]);
  });

  it("400 soal", async () => {
    const body = Array.from({ length: 400 }, (_, at) =>
      lines(`${at + 1}. Soal ke-${at + 1}?\nA. a\nB. b\nC. c\nD. d\nKunci: C`),
    ).flat();
    const { questions, problems } = await parse(body);
    expect(questions).toHaveLength(400);
    expect(problems).toEqual([]);
  });

  it("berkas yang bukan Word ditolak", async () => {
    await expect(parseQuestionDocument(new Uint8Array([1, 2, 3]))).rejects.toBeInstanceOf(
      DocxError,
    );
  });
});
