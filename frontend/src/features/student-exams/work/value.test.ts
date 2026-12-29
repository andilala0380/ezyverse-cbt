import { describe, expect, it } from "vitest";

import type { AnswerValue } from "@/shared/lib/answer-value";

import type { PaperQuestion } from "../api";

import { isAnswered, pickByLetter, setEntry, toggleChoice } from "./value";

const part = (id: string) => ({ id, content: id });
const question = (type: string): PaperQuestion => ({
  id: "q",
  number: 1,
  type,
  content: "",
  options: [part("o1"), part("o2")],
  statements: [],
  version: 0,
});

describe("nilai jawaban (Q-145)", () => {
  it("dijawab bila ada isian apa pun; kosong dan spasi saja belum", () => {
    const empty: AnswerValue[] = [null, "", "  \n", [], {}];
    const filled: AnswerValue[] = ["o1", ["o1"], { s1: false }, { l1: 0 }];
    for (const value of empty) expect(isAnswered(value)).toBe(false);
    for (const value of filled) expect(isAnswered(value)).toBe(true);
  });

  it("isian terakhir yang dilepas menjadi null", () => {
    expect(toggleChoice(["a", "b"], "a")).toEqual(["b"]);
    expect(toggleChoice(["b"], "b")).toBeNull();
    expect(setEntry({ a: 1 }, "b", 0)).toEqual({ a: 1, b: 0 });
    expect(setEntry({ a: 1, b: 0 }, "a", 2)).toEqual({ a: 2, b: 0 });
    expect(setEntry({ b: 0 }, "b", undefined)).toBeNull();
  });

  it("A–E memilih opsi menurut urutan layar, hanya pada soal beropsi", () => {
    expect(pickByLetter(question("multiple_choice"), null, "b")).toBe("o2");
    expect(pickByLetter(question("true_false"), "o2", "A")).toBe("o1");
    expect(pickByLetter(question("complex_multiple_choice"), ["o1"], "b")).toEqual(["o1", "o2"]);
    expect(pickByLetter(question("multiple_choice"), null, "c")).toBeUndefined();
    expect(pickByLetter(question("multiple_choice"), null, "f")).toBeUndefined();
    expect(pickByLetter(question("essay"), null, "a")).toBeUndefined();
  });
});
