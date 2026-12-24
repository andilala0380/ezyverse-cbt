import { describe, expect, it } from "vitest";

import { createQuestionTemplate, parseQuestionWorkbook, WorkbookError, XLSX_MIME } from ".";
import { TEMPLATE_EXAMPLES } from "./template";

async function bytes(blob: Blob): Promise<Uint8Array> {
  return new Uint8Array(await blob.arrayBuffer());
}

describe("parseQuestionWorkbook", () => {
  it("template terbaca kembali menjadi satu soal sah per tipe", async () => {
    const template = await createQuestionTemplate();
    expect(template.type).toBe(XLSX_MIME);
    const result = await parseQuestionWorkbook(await bytes(template));
    if (!result.ok) throw new Error(JSON.stringify(result.errors));
    expect(result.body.format).toBe("xlsx");
    expect(result.body.questions.map((question) => question.type)).toEqual([
      "multiple_choice",
      "complex_multiple_choice",
      "true_false",
      "multiple_true_false",
      "matching",
      "essay",
    ]);
    expect(result.body.questions.map((question) => question.content)).toEqual(
      TEMPLATE_EXAMPLES.map((example) => example.soal),
    );
    expect(result.body.questions[1]?.options?.filter((option) => option.is_correct)).toHaveLength(
      2,
    );
    expect(result.body.questions[4]?.pairs).toEqual([
      { left_content: "Jepang", right_content: "Tokyo" },
      { left_content: "Prancis", right_content: "Paris" },
    ]);
  });

  it("berkas bukan .xlsx melempar WorkbookError", async () => {
    await expect(parseQuestionWorkbook(new TextEncoder().encode("teks"))).rejects.toBeInstanceOf(
      WorkbookError,
    );
  });
});
