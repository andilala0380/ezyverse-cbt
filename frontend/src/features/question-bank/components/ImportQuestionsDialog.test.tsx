import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import { renderWithProviders } from "../../../test/render";
import { createQuestionTemplate, WorkbookError } from "../xlsx-import";
import ImportQuestionsDialog from "./ImportQuestionsDialog";

const mocks = vi.hoisted(() => ({
  importQuestions: vi.fn(),
  parse: vi.fn(),
  useJob: vi.fn(),
}));
vi.mock("../api", () => ({ importQuestions: mocks.importQuestions }));
vi.mock("@/shared/lib/import-job", () => ({ useJob: mocks.useJob }));
vi.mock("../xlsx-import", async (original) => ({
  ...(await original<object>()),
  parseQuestionWorkbook: mocks.parse,
}));

const PACKAGE = "p1";
const question = { type: "essay", content: "Jelaskan." };
const body = { format: "xlsx", questions: [question] };
const conflict = (code: string, details: Record<string, unknown>) =>
  new ApiError(409, { code: code as "duplicates", message: "Ditolak.", details });

function submit() {
  renderWithProviders(<ImportQuestionsDialog packageId={PACKAGE} onClose={vi.fn()} />);
  const file = new File(["x"], "soal.xlsx");
  fireEvent.change(screen.getByLabelText("Berkas"), { target: { files: [file] } });
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
}

beforeEach(() => {
  mocks.parse.mockResolvedValue({ ok: true, body });
  mocks.useJob.mockReturnValue({ job: undefined, jobError: null, ended: false });
});
afterEach(() => vi.resetAllMocks());

describe("import Excel (PRD QB-13)", () => {
  it("galat baris tampil dan tidak ada yang dikirim", async () => {
    mocks.parse.mockResolvedValue({
      ok: false,
      errors: [{ row: 3, field: "kunci", code: "invalid_key" }],
    });
    submit();
    expect(
      await screen.findByText("Baris 3, kunci: Kunci tidak cocok dengan pilihan jawaban."),
    ).toBeTruthy();
    expect(mocks.importQuestions).not.toHaveBeenCalled();
  });

  it("berkas yang bukan Excel ditolak", async () => {
    mocks.parse.mockRejectedValue(new WorkbookError("not_xlsx" as never));
    submit();
    expect((await screen.findByRole("alert")).textContent).toContain("tidak didukung");
  });

  it("berkas tanpa soal ditolak", async () => {
    mocks.parse.mockResolvedValue({ ok: true, body: { format: "xlsx", questions: [] } });
    submit();
    await screen.findByRole("alert");
    expect(mocks.importQuestions).not.toHaveBeenCalled();
  });

  it("duplikat menunggu keputusan; keputusan dikirim dengan kunci idempotensi baru", async () => {
    mocks.importQuestions.mockRejectedValueOnce(
      conflict("duplicates", {
        duplicates: [
          { number: 1, match: "exact", existing_number: 4, file_number: null },
          { number: 2, match: "similar", existing_number: null, file_number: 1 },
        ],
      }),
    );
    let finish!: (id: string) => void;
    mocks.importQuestions.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
    submit();
    const list = await screen.findByRole("list", { name: "Soal duplikat" });
    expect(within(list).getByText("Soal 1: Sama persis dengan soal 4 di paket")).toBeTruthy();
    expect(within(list).getByText("Soal 2: Mirip dengan soal 1 di berkas ini")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Lewati Duplikat" }));
    await waitFor(() => expect(mocks.importQuestions).toHaveBeenCalledTimes(2));
    const [first, second] = mocks.importQuestions.mock.calls;
    expect(second?.[1]).toEqual({ ...body, duplicate_mode: "skip" });
    expect(second?.[2]).not.toBe(first?.[2]);
    // Daftarnya tetap tampil selama keputusan dikirim.
    expect(screen.getByRole("list", { name: "Soal duplikat" })).toBeTruthy();
    await act(async () => finish("job-1"));
    expect(mocks.useJob).toHaveBeenLastCalledWith("job-1", expect.anything());
  });

  it("soal tanpa kunci dari server disebut nomornya", async () => {
    mocks.importQuestions.mockRejectedValue(conflict("missing_answer_key", { numbers: [2, 5] }));
    submit();
    expect(await screen.findByText("Tanpa kunci jawaban: soal 2, 5.")).toBeTruthy();
  });

  it("templat yang diunduh dapat dibaca kembali tanpa galat", async () => {
    const { parseQuestionWorkbook } =
      await vi.importActual<typeof import("../xlsx-import")>("../xlsx-import");
    const parsed = await parseQuestionWorkbook(await createQuestionTemplate());
    expect(parsed.ok && parsed.body.questions).toHaveLength(6);
  });
});
