import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";

import {
  ALL_PERMISSIONS,
  questionPage,
  renderBank,
  samplePackage,
  sampleQuestion,
} from "./test-utils";

const api = vi.hoisted(() => ({
  listPackages: vi.fn(),
  getPackage: vi.fn(),
  createPackage: vi.fn(),
  renamePackage: vi.fn(),
  deletePackage: vi.fn(),
  copyPackage: vi.fn(),
  listQuestions: vi.fn(),
  getQuestion: vi.fn(),
  createQuestion: vi.fn(),
  updateQuestion: vi.fn(),
  deleteQuestion: vi.fn(),
  importQuestions: vi.fn(),
  listPassages: vi.fn(),
  createPassage: vi.fn(),
  updatePassage: vi.fn(),
  deletePassage: vi.fn(),
  uploadMedia: vi.fn(),
  listSubjects: vi.fn(),
  listExamTypes: vi.fn(),
}));
vi.mock("../api", () => api);

const PACKAGE = "/admin/question-packages/p1";
const passage = {
  id: "w1",
  package_id: "p1",
  title: "Teks Banjir",
  content: "Isi wacana",
  media: {},
  media_stats: { image: 2, audio: 0, video: 0 },
};

beforeEach(() => {
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  });
  api.listPackages.mockResolvedValue({ items: [samplePackage()], next_cursor: null });
  api.getPackage.mockResolvedValue(samplePackage());
  api.listQuestions.mockResolvedValue(questionPage([sampleQuestion()]));
  api.getQuestion.mockResolvedValue(sampleQuestion());
  api.listPassages.mockResolvedValue({ items: [passage], next_cursor: null });
  api.listSubjects.mockResolvedValue([{ id: "s1", code: "BING", name: "Bahasa Inggris" }]);
  api.listExamTypes.mockResolvedValue([{ id: "t1", code: "PSAT", name: "Penilaian Akhir" }]);
});
afterEach(() => {
  act(() => useSession.getState().clear());
  vi.resetAllMocks();
});

const fail = (code: string, details: Record<string, unknown> = {}) =>
  new ApiError(422, { code: code as "validation_failed", message: "Ditolak server.", details });
/** Daftar combobox dibuka lewat tombolnya; di jsdom mengetik saja tidak membukanya. */
async function choosePassage(title: string) {
  const input = await screen.findByRole("combobox", { name: "Wacana" });
  fireEvent.click(
    within(input.parentElement as HTMLElement).getByRole("button", { name: "Tampilkan pilihan" }),
  );
  fireEvent.click(await screen.findByRole("option", { name: title }));
}
const type = (name: string, value: string) =>
  fireEvent.change(screen.getByRole("textbox", { name }), { target: { value } });

describe("daftar paket (PRD QB-01)", () => {
  it("menampilkan kode, mapel, jenis, dan guru; paket terkunci diberi badge", async () => {
    api.listPackages.mockResolvedValue({
      items: [samplePackage({ locked: true })],
      next_cursor: null,
    });
    renderBank("/admin/question-packages");
    const row = (await screen.findByRole("link", { name: "PSAT Bahasa Inggris" })).closest("tr");
    const cells = within(row as HTMLElement);
    for (const text of ["BING-X-PSAT-001", "Terkunci", "Bu Guru"]) {
      expect(cells.getByText(text)).toBeTruthy();
    }
    expect(await cells.findByText("Bahasa Inggris")).toBeTruthy();
    expect(await cells.findByText("Penilaian Akhir")).toBeTruthy();
  });

  it("paket yang masih dipakai ujian tidak terhapus dan alasannya tampil", async () => {
    api.deletePackage.mockRejectedValue(
      fail("validation_failed", { fields: [{ field: "id", code: "in_use" }] }),
    );
    renderBank("/admin/question-packages");
    fireEvent.click(await screen.findByRole("button", { name: "Aksi untuk PSAT Bahasa Inggris" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Hapus" }));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Hapus" }));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("masih dipakai ujian");
  });
});

describe("daftar soal (PRD QB-11, QB-12; Q-135)", () => {
  it("badge dan banner Tanpa Kunci; tombolnya menyaring dan filter terbawa ke editor", async () => {
    api.listQuestions.mockResolvedValue(questionPage([sampleQuestion({ missing_key: true })], 1));
    renderBank(PACKAGE);
    expect(await screen.findByText("Tanpa Kunci")).toBeTruthy();
    expect(screen.getByText(/1 soal belum memiliki kunci jawaban/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Tampilkan soalnya" }));
    await waitFor(() =>
      expect(api.listQuestions).toHaveBeenLastCalledWith(
        "p1",
        expect.objectContaining({ missing_key: "true" }),
      ),
    );
    const edit = await screen.findByRole("link", { name: "Ubah soal 1" });
    expect(edit.getAttribute("href")).toBe(`${PACKAGE}/questions/q1?key=missing`);
  });

  it("paket terkunci: hanya lihat, dengan alasan dan tombol Salin Paket", async () => {
    api.getPackage.mockResolvedValue(samplePackage({ locked: true }));
    api.copyPackage.mockResolvedValue(samplePackage({ id: "p2", code: "BING-X-PSAT-002" }));
    const router = renderBank(PACKAGE);
    expect(await screen.findByText(/Paket ini terkunci/)).toBeTruthy();
    expect(await screen.findByRole("link", { name: "Lihat soal 1" })).toBeTruthy();
    for (const name of ["Tambah soal", "Import Excel", "Hapus soal 1"]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
    fireEvent.click(screen.getByRole("button", { name: "Salin Paket" }));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Salin Paket" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/admin/question-packages/p2"));
  });

  it("paket yang dibagikan untuk dilihat tidak dapat diubah atau disalin", async () => {
    api.getPackage.mockResolvedValue(
      samplePackage({ shares: [{ user_id: "teman", mode: "view" }] }),
    );
    renderBank(PACKAGE, ALL_PERMISSIONS, "teman");
    expect(await screen.findByText(/dibagikan oleh Bu Guru/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Salin Paket" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Tambah soal" })).toBeNull();
  });
});

describe("editor soal", () => {
  it("Simpan & Tambah mengosongkan isian; tipe dan wacana tetap terpilih (PRD QB-05)", async () => {
    api.createQuestion.mockResolvedValue(sampleQuestion({ number: 7 }));
    renderBank(`${PACKAGE}/questions/new`);
    await choosePassage("Teks Banjir");
    type("Soal", "Apa penyebabnya?");
    for (const [letter, text] of Object.entries({ A: "Hujan", B: "Angin", C: "Api", D: "Es" })) {
      type(`Pilihan ${letter}`, text);
    }
    fireEvent.click(screen.getByRole("radio", { name: "A adalah kunci" }));
    fireEvent.click(screen.getByRole("radio", { name: "B adalah kunci" }));
    fireEvent.click(screen.getByRole("button", { name: "Simpan & Tambah" }));

    await waitFor(() => expect(api.createQuestion).toHaveBeenCalledOnce());
    expect(api.createQuestion).toHaveBeenCalledWith(
      "p1",
      expect.objectContaining({
        type: "multiple_choice",
        passage_id: "w1",
        content: "Apa penyebabnya?",
        options: [
          { id: null, content: "Hujan", is_correct: false },
          { id: null, content: "Angin", is_correct: true },
          { id: null, content: "Api", is_correct: false },
          { id: null, content: "Es", is_correct: false },
        ],
      }),
    );
    const content = screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Soal" });
    await waitFor(() => expect(content.value).toBe(""));
    expect(screen.getByRole<HTMLInputElement>("combobox", { name: "Wacana" }).value).toBe(
      "Teks Banjir",
    );
    expect(screen.queryByRole("radio", { checked: true })).toBeNull();
  });

  it("isian kosong ditandai tanpa mengirim; opsi kembar dari server tampil di daftar opsi", async () => {
    renderBank(`${PACKAGE}/questions/q1`);
    await screen.findByRole("heading", { name: "Ubah soal 1" });
    type("Pilihan B", " ");
    fireEvent.click(screen.getByRole("button", { name: "Simpan" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Wajib diisi");
    expect(api.updateQuestion).not.toHaveBeenCalled();

    type("Pilihan B", "Jakarta");
    api.updateQuestion.mockRejectedValue(fail("duplicate_options", { numbers: [1] }));
    fireEvent.click(screen.getByRole("button", { name: "Simpan" }));
    const group = screen.getByRole("group", { name: "Pilihan jawaban" });
    await waitFor(() => expect(within(group).getByRole("alert").textContent).toContain("kembar"));
  });

  it("menyimpan perubahan kembali ke daftar dengan filternya", async () => {
    api.updateQuestion.mockResolvedValue(sampleQuestion());
    const router = renderBank(`${PACKAGE}/questions/q1?key=missing`);
    await screen.findByRole("heading", { name: "Ubah soal 1" });
    type("Soal", "Ibu kota Jepang?");
    fireEvent.click(screen.getByRole("button", { name: "Simpan" }));
    await waitFor(() => expect(router.state.location.pathname).toBe(PACKAGE));
    expect(router.state.location.search).toBe("?key=missing");
    expect(api.updateQuestion.mock.calls[0]?.[2]).toMatchObject({
      options: [{ id: "o1" }, { id: "o2" }],
    });
  });

  it("perubahan yang belum disimpan ditanyakan sebelum pindah halaman", async () => {
    const router = renderBank(`${PACKAGE}/questions/q1`);
    await screen.findByRole("heading", { name: "Ubah soal 1" });
    type("Soal", "Berubah");
    fireEvent.click(screen.getByRole("link", { name: /Kembali ke/ }));
    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    expect(router.state.location.pathname).toBe(`${PACKAGE}/questions/q1`);
  });

  it("PG Kompleks yang dijadikan PG menyisakan satu kunci", async () => {
    renderBank(`${PACKAGE}/questions/new`);
    const pick = async (name: string) => {
      fireEvent.click(await screen.findByRole("combobox", { name: "Jenis soal" }));
      const option = await screen.findByRole("option", { name });
      // Base UI hanya memilih opsi yang tersorot penunjuk.
      fireEvent.mouseMove(option);
      fireEvent.click(option);
    };
    await pick("Pilihan Ganda Kompleks");
    fireEvent.click(await screen.findByRole("checkbox", { name: "A adalah kunci" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "C adalah kunci" }));
    await pick("Pilihan Ganda");
    await waitFor(() => expect(screen.getAllByRole("radio", { checked: true })).toHaveLength(1));
  });

  it("pratinjau mengikuti ketikan", async () => {
    renderBank(`${PACKAGE}/questions/q1`);
    fireEvent.click(await screen.findByRole("button", { name: "Pratinjau" }));
    const panel = await screen.findByRole("complementary", { name: "Pratinjau" });
    type("Soal", "Teks **baru**");
    await waitFor(() => expect(panel.querySelector("strong")?.textContent).toBe("baru"));
  });
});

describe("wacana (PRD QB-05)", () => {
  it("daftar menampilkan jumlah media; wacana yang dipakai soal tidak terhapus", async () => {
    api.deletePassage.mockRejectedValue(
      fail("validation_failed", { fields: [{ field: "id", code: "in_use" }] }),
    );
    renderBank(PACKAGE);
    fireEvent.click(await screen.findByRole("button", { name: "Wacana (1)" }));
    const dialog = await screen.findByRole("dialog", { name: "Wacana paket" });
    expect(within(dialog).getByText("2 gambar")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Hapus Teks Banjir" }));
    const confirm = await screen.findByRole("alertdialog");
    fireEvent.click(within(confirm).getByRole("button", { name: "Hapus" }));
    expect((await within(confirm).findByRole("alert")).textContent).toContain("dipakai soal");
  });

  it("wacana yang dibuat dari editor soal langsung terpilih", async () => {
    const created = { ...passage, id: "w2", title: "Teks Gempa" };
    api.createPassage.mockResolvedValue(created);
    renderBank(`${PACKAGE}/questions/new`);
    fireEvent.click(await screen.findByRole("button", { name: "Wacana baru" }));
    const dialog = await screen.findByRole("dialog", { name: "Wacana baru" });
    api.listPassages.mockResolvedValue({ items: [passage, created], next_cursor: null });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Judul" }), {
      target: { value: "Teks Gempa" },
    });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Isi wacana" }), {
      target: { value: "Isi" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Simpan wacana" }));
    await waitFor(() =>
      expect(screen.getByRole<HTMLInputElement>("combobox", { name: "Wacana" }).value).toBe(
        "Teks Gempa",
      ),
    );
  });
});
