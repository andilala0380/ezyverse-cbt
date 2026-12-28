import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import { renderWithProviders } from "../../../test/render";
import { createQuestionTemplate, WorkbookError } from "../xlsx-import";
import { docx, image, p, PNG } from "../docx-import/fixtures/docx";
import ImportQuestionsDialog from "./ImportQuestionsDialog";

const mocks = vi.hoisted(() => ({
  importQuestions: vi.fn(),
  uploadMedia: vi.fn(),
  parse: vi.fn(),
  useJob: vi.fn(),
}));
vi.mock("../api", () => ({
  importQuestions: mocks.importQuestions,
  uploadMedia: mocks.uploadMedia,
}));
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

function submit(file = new File(["x"], "soal.xlsx")) {
  const view = renderWithProviders(<ImportQuestionsDialog packageId={PACKAGE} onClose={vi.fn()} />);
  fireEvent.change(screen.getByLabelText("Berkas"), { target: { files: [file] } });
  fireEvent.click(screen.getByRole("button", { name: "Import" }));
  return view;
}

beforeEach(() => {
  mocks.parse.mockResolvedValue({ ok: true, body });
  mocks.useJob.mockReturnValue({ job: undefined, jobError: null, ended: false });
});
afterEach(() => vi.resetAllMocks());

describe("import Excel (PRD QB-09, QB-13)", () => {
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

describe("import Word (PRD QB-08; Q-155 opsi a)", () => {
  const IMAGES = { r1: { name: "a.png", bytes: PNG }, r2: { name: "b.png", bytes: PNG } };
  const word = async (body: string[]) =>
    new File([(await docx(body, IMAGES)) as BlobPart], "soal.docx");
  const essay = (at: number, ...content: string[]) => [
    p(`${at}. Jelaskan. `, ...content),
    p("Pembahasan: Ya."),
  ];
  const importButton = () => screen.findByRole("button", { name: "Import" });

  it("masalah soal tampil dengan nomor dan cuplikan; tidak ada yang diunggah atau dikirim", async () => {
    submit(await word([p("1. Lihat ", image("r1")), p("A. a"), p("B. b")]));
    expect(await screen.findByText("Soal 1 (“Lihat”): Kunci jawaban belum ditulis.")).toBeTruthy();
    expect(mocks.uploadMedia).not.toHaveBeenCalled();
    expect(mocks.importQuestions).not.toHaveBeenCalled();
  });

  it("gambar diunggah sekali, lalu soal dikirim; Lewati Duplikat tidak mengunggah lagi", async () => {
    mocks.uploadMedia.mockResolvedValue({ id: "m1" });
    mocks.importQuestions.mockRejectedValueOnce(
      conflict("duplicates", {
        duplicates: [{ number: 1, match: "exact", existing_number: 4, file_number: null }],
      }),
    );
    mocks.importQuestions.mockResolvedValueOnce("job-1");
    submit(await word([...essay(1, image("r1", "Peta")), ...essay(2, image("r1", "Peta"))]));
    fireEvent.click(await screen.findByRole("button", { name: "Lewati Duplikat" }));
    await waitFor(() => expect(mocks.importQuestions).toHaveBeenCalledTimes(2));
    expect(mocks.uploadMedia).toHaveBeenCalledTimes(1);
    const sent = mocks.importQuestions.mock.calls[1]?.[1];
    expect(sent).toMatchObject({ format: "docx", duplicate_mode: "skip" });
    for (const { content } of sent.questions) expect(content).toContain("![Peta](media:m1)");
  });

  it("gambar gagal: tidak ada soal yang dikirim, dan percobaan ulang hanya mengunggah sisanya", async () => {
    mocks.uploadMedia.mockResolvedValueOnce({ id: "m1" });
    mocks.uploadMedia.mockRejectedValueOnce(
      new ApiError(422, {
        code: "validation_failed",
        message: "Periksa isian.",
        details: { fields: [{ field: "file", code: "too_large" }] },
      }),
    );
    submit(await word([...essay(1, image("r1")), ...essay(2, image("r2"))]));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toMatch(/^Gambar di soal 2 gagal diunggah: Berkas terlalu besar/);
    expect(mocks.importQuestions).not.toHaveBeenCalled();

    mocks.uploadMedia.mockResolvedValue({ id: "m2" });
    mocks.importQuestions.mockResolvedValue("job-1");
    fireEvent.click(await importButton());
    await waitFor(() => expect(mocks.importQuestions).toHaveBeenCalledTimes(1));
    expect(mocks.uploadMedia).toHaveBeenCalledTimes(3);
  });

  it("dialog yang ditutup selama mengunggah tidak mengirim soal", async () => {
    let finish!: (media: { id: string }) => void;
    mocks.uploadMedia.mockReturnValue(new Promise((resolve) => (finish = resolve)));
    const { unmount } = submit(await word(essay(1, image("r1"))));
    expect(await screen.findByText("Mengunggah gambar: 0 dari 1")).toBeTruthy();
    unmount();
    await act(async () => finish({ id: "m1" }));
    expect(mocks.importQuestions).not.toHaveBeenCalled();
  });

  it("bagian yang tidak terbaca ditampilkan dulu, lalu soal yang terbaca diimpor", async () => {
    mocks.importQuestions.mockResolvedValue("job-1");
    submit(await word([...essay(1), p("2. Hanya satu opsi"), p("A. a")]));
    const list = await screen.findByRole("list", { name: "Bagian yang tidak terbaca" });
    expect(list.textContent).toBe("2. Hanya satu opsi A. a");
    expect(screen.getByText(/^1 soal terbaca/)).toBeTruthy();
    expect(mocks.importQuestions).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Impor yang Terbaca" }));
    await waitFor(() => expect(mocks.importQuestions).toHaveBeenCalledTimes(1));
    expect(mocks.importQuestions.mock.calls[0]?.[1].questions).toHaveLength(1);
  });

  it("berkas Word yang rusak dan tanpa soal ditolak", async () => {
    submit(new File(["x"], "rusak.DOCX"));
    expect((await screen.findByRole("alert")).textContent).toContain("tidak didukung");
    fireEvent.change(screen.getByLabelText("Berkas"), {
      target: { files: [await word([p("Hanya judul")])] },
    });
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.click(await importButton());
    await screen.findByRole("alert");
    expect(mocks.importQuestions).not.toHaveBeenCalled();
  });
});
