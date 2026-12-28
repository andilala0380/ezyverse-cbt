import { describe, expect, it } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import type { Question } from "./api";
import {
  emptyQuestion,
  parseWeight,
  questionBody,
  questionSchema,
  type QuestionValues,
  serverErrors,
  valuesOf,
} from "./schema";

const TRUTH = ["Benar", "Salah"] as const;

const question = (over: Partial<Question>): Question => ({
  id: "q1",
  package_id: "p1",
  number: 1,
  type: "multiple_choice",
  content: "Soal",
  explanation: null,
  weight: 1,
  passage_id: null,
  options: [],
  statements: [],
  pairs: [],
  media: {},
  missing_key: false,
  created_at: "2026-12-28T00:00:00Z",
  updated_at: "2026-12-28T00:00:00Z",
  ...over,
});

const errorsOf = (values: QuestionValues) =>
  (questionSchema.safeParse(values).error?.issues ?? []).map(
    (issue) => `${issue.path.join(".")}:${issue.message}`,
  );

describe("form soal (PRD QB-03, QB-07; Q-126)", () => {
  it.each([
    question({
      options: [
        { id: "o1", content: "A", is_correct: true },
        { id: "o2", content: "B", is_correct: false },
      ],
    }),
    question({
      type: "true_false",
      options: [
        { id: "o1", content: "Ya", is_correct: false },
        { id: "o2", content: "Tidak", is_correct: true },
      ],
    }),
    question({
      type: "multiple_true_false",
      statements: [{ id: "s1", content: "P", is_true: false }],
    }),
    question({
      type: "matching",
      pairs: [
        { id: "m1", left_content: "a", right_content: "1" },
        { id: "m2", left_content: "b", right_content: "2" },
      ],
    }),
    question({ type: "essay", explanation: "Rubrik", weight: 2.5, passage_id: "w1" }),
  ])("menyunting $type tanpa perubahan mengirim isi dan ID yang sama", (source) => {
    const values = valuesOf(source, TRUTH);
    expect(errorsOf(values)).toEqual([]);
    expect(questionBody(values)).toEqual({
      type: source.type,
      passage_id: source.passage_id,
      content: source.content,
      explanation: source.explanation,
      weight: source.weight,
      options: source.options,
      statements: source.statements,
      pairs: source.pairs,
    });
  });

  it("hanya daftar milik tipenya yang diperiksa dan dikirim", () => {
    const values = { ...emptyQuestion(TRUTH, { type: "essay" }), content: "Jelaskan." };
    expect(errorsOf(values)).toEqual([]);
    expect(questionBody(values)).toMatchObject({ options: [], statements: [], pairs: [] });
  });

  it("isian kosong, kunci, dan bobot ditandai di tempatnya", () => {
    const values = { ...emptyQuestion(TRUTH, { optionCount: 2 }), weight: "0" };
    expect(errorsOf(values)).toEqual([
      "content:required",
      "weight:invalid",
      "options.0.content:required",
      "options.1.content:required",
      "options.root:missing_key",
    ]);
    const truth = { ...emptyQuestion(TRUTH, { type: "true_false" }), content: "x" };
    expect(errorsOf(truth)).toEqual(["truth.root:missing_key"]);
    const many = { ...emptyQuestion(TRUTH, { type: "multiple_true_false" }), content: "x" };
    expect(errorsOf(many)).toContain("statements.0.is_true:required");
  });

  it("bobot menerima koma, paling banyak dua desimal", () => {
    expect(["1", "2,5", "9999.99"].map(parseWeight)).toEqual([1, 2.5, 9999.99]);
    expect(["", "0", "1.234", "10000", "-1", "a"].map(parseWeight)).toEqual(Array(6).fill(null));
  });
});

describe("galat server", () => {
  const fail = (code: string, details: Record<string, unknown>) =>
    new ApiError(422, { code: code as "validation_failed", message: "x", details });
  const fields = (...items: [string, string][]) =>
    fail("validation_failed", { fields: items.map(([field, code]) => ({ field, code })) });

  it("ditunjukkan di isian yang bersangkutan", () => {
    expect(
      serverErrors(
        fields(["options[1].content", "invalid"], ["options", "invalid"], ["lain", "x"]),
        "true_false",
      ),
    ).toEqual([
      { path: "truth.1.content", code: "invalid" },
      { path: "truth.root", code: "invalid" },
    ]);
    expect(serverErrors(fields(["pairs[0].left_content", "required"]), "matching")).toEqual([
      { path: "pairs.0.left_content", code: "required" },
    ]);
  });

  it("kunci kosong dan opsi kembar ditunjukkan di daftar opsi", () => {
    expect(serverErrors(fail("missing_answer_key", { numbers: [3] }), "multiple_choice")).toEqual([
      { path: "options.root", code: "missing_key" },
    ]);
    expect(serverErrors(fail("duplicate_options", { numbers: [3] }), "matching")).toEqual([
      { path: "pairs.root", code: "duplicate_options" },
    ]);
    expect(serverErrors(fail("package_locked", {}), "matching")).toEqual([]);
  });
});
