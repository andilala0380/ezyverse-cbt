import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import { renderWithProviders } from "../../../test/render";
import type { QuestionPackage } from "../api";
import { ExportPackageDialog } from "./ExportPackageDialog";

const mocks = vi.hoisted(() => ({
  listQuestions: vi.fn(),
  listPassages: vi.fn(),
  exportQuestions: vi.fn(),
  downloadBlob: vi.fn(),
}));
vi.mock("../api", () => ({
  listQuestions: mocks.listQuestions,
  listPassages: mocks.listPassages,
  listSubjects: () => Promise.reject(new Error("tanpa izin")),
  listExamTypes: () => Promise.resolve([{ id: "t1", name: "PSAT" }]),
}));
vi.mock("../docx-export", () => ({ exportQuestions: mocks.exportQuestions }));
vi.mock("@/shared/lib/download", () => ({ downloadBlob: mocks.downloadBlob }));

const PKG = {
  id: "p1",
  code: "IPA-X-PSAT-001",
  name: "Ulangan IPA",
  subject_id: "s1",
  exam_type_id: "t1",
  grade_level: 10,
} as QuestionPackage;
const FILE = { name: "Soal_IPA-X-PSAT-001.docx", blob: new Blob(["x"]), missing: [] as number[] };

const open = () => {
  const onClose = vi.fn();
  const view = renderWithProviders(<ExportPackageDialog pkg={PKG} onClose={onClose} />);
  return { ...view, onClose };
};

beforeEach(() => {
  mocks.listQuestions.mockImplementation(async (_id, { cursor }: { cursor?: string }) =>
    cursor
      ? { items: [{ id: "q2" }], next_cursor: null }
      : { items: [{ id: "q1" }], next_cursor: "c" },
  );
  mocks.listPassages.mockResolvedValue({ items: [], next_cursor: null });
  mocks.exportQuestions.mockResolvedValue(FILE);
});
afterEach(() => vi.resetAllMocks());

describe("export paket ke Word (PRD QB-10)", () => {
  it("semua halaman soal disusun, diunduh sekali, lalu dialog tertutup", async () => {
    const { onClose } = open();
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(mocks.downloadBlob).toHaveBeenCalledExactlyOnceWith(FILE.name, FILE.blob);
    const [source] = mocks.exportQuestions.mock.calls[0] ?? [];
    expect(source.questions).toEqual([{ id: "q1" }, { id: "q2" }]);
    // Nama mapel tidak dapat dimuat; export tetap berjalan tanpanya.
    expect(source.info).toMatchObject({ subject: undefined, examType: "PSAT", grade: 10 });
    expect(source.linkOf({ id: "q1" })).toBe(
      `${window.location.origin}/admin/question-packages/p1/questions/q1`,
    );
  });

  it("gambar yang gagal dimuat disebut nomor soalnya dan dialog tetap terbuka", async () => {
    mocks.exportQuestions.mockResolvedValue({ ...FILE, missing: [2, 7] });
    const { onClose } = open();
    expect(await screen.findByText(/gambar di soal 2, 7 gagal dimuat/)).toBeTruthy();
    expect(mocks.downloadBlob).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("paket tanpa soal tidak menghasilkan berkas", async () => {
    mocks.listQuestions.mockResolvedValue({ items: [], next_cursor: null });
    open();
    expect(await screen.findByText("Paket ini belum berisi soal.")).toBeTruthy();
    expect(mocks.exportQuestions).not.toHaveBeenCalled();
    expect(mocks.downloadBlob).not.toHaveBeenCalled();
  });

  it("galat server tampil dan dapat dicoba lagi", async () => {
    mocks.listQuestions.mockRejectedValueOnce(
      new ApiError(404, { code: "not_found", message: "Paket tidak ditemukan.", details: {} }),
    );
    const { onClose } = open();
    expect((await screen.findByRole("alert")).textContent).toBe("Paket tidak ditemukan.");
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(mocks.downloadBlob).toHaveBeenCalledTimes(1);
  });

  it("menutup dialog membatalkan unduhan", async () => {
    let finish!: (file: typeof FILE) => void;
    mocks.exportQuestions.mockImplementation((_source, { onProgress }) => {
      onProgress(1, 3);
      return new Promise((resolve) => (finish = resolve));
    });
    const { unmount } = open();
    expect(await screen.findByText("Memuat gambar: 1 dari 3")).toBeTruthy();
    const { signal } = mocks.exportQuestions.mock.calls[0]?.[1] ?? {};
    unmount();
    expect(signal.aborted).toBe(true);
    await act(async () => finish(FILE));
    expect(mocks.downloadBlob).not.toHaveBeenCalled();
  });
});
