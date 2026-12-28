import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Route, Routes } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import { renderWithProviders } from "../../../test/render";
import type { AnswerDraft, ExamState, Paper, PaperQuestion } from "../api";

import WorkPage from "./WorkPage";

const mocks = vi.hoisted(() => ({
  getPaper: vi.fn(),
  getExamState: vi.fn(),
  saveAnswer: vi.fn(),
  syncAnswers: vi.fn(),
  submitExam: vi.fn(),
}));
vi.mock("../api", () => ({ ...mocks, listStudentExams: vi.fn(), startExam: vi.fn() }));
// Isi soal polos: chunk Markdown dan KaTeX diuji sendiri di `markdown-renderer.test.tsx`.
vi.mock("@/shared/ui/markdown-renderer", () => ({
  MarkdownRenderer: ({ children }: { children: string }) => <span>{children}</span>,
}));

const SCHOOL = "SMA Uji";
const ZONE = "Asia/Jakarta";
const MINUTE = 60_000;
const part = (id: string, content: string) => ({ id, content });

function question(number: number, over: Partial<PaperQuestion>): PaperQuestion {
  return {
    id: `q${number}`,
    number,
    type: "multiple_choice",
    content: `Isi soal ${number}`,
    options: [],
    statements: [],
    version: 0,
    ...over,
  };
}

const QUESTIONS = [
  question(1, { options: [part("a1", "Satu"), part("a2", "Dua")] }),
  question(2, {
    type: "complex_multiple_choice",
    options: [part("b1", "Merah"), part("b2", "Biru")],
    passage_id: "p1",
  }),
  question(3, { type: "multiple_true_false", statements: [part("s1", "Bumi bulat")] }),
  question(4, {
    type: "matching",
    matching: {
      left: [part("l1", "Bandung")],
      right: [
        { index: 0, content: "DKI" },
        { index: 1, content: "Jawa Barat" },
      ],
    },
  }),
  question(5, { type: "essay" }),
];

function paper(over: Partial<Paper> = {}): Paper {
  const now = Date.now();
  return {
    participant_id: "p",
    exam_id: "e1",
    title: "PAS Matematika",
    started_at: new Date(now).toISOString(),
    deadline: new Date(now + 90 * MINUTE).toISOString(),
    server_now: new Date(now).toISOString(),
    student: { name: "Budi Santoso", photo_url: null },
    questions: QUESTIONS,
    passages: [{ id: "p1", title: "Wacana Warna", content: "Isi wacana" }],
    media: {},
    ...over,
  };
}

function state(over: Partial<ExamState> = {}): ExamState {
  const { started_at, deadline, server_now } = paper();
  return {
    participant_id: "p",
    status: "berlangsung",
    started_at,
    deadline,
    server_now,
    answers: [],
    ...over,
  };
}

function fail(status: number, code: string, details: Record<string, unknown> = {}) {
  return new ApiError(status, { code, message: "", details } as never);
}

function open() {
  return renderWithProviders(
    <Routes>
      <Route path="/exam/:id/kerjakan" element={<WorkPage title={SCHOOL} timeZone={ZONE} />} />
      <Route path="/exam/:id/hasil" element={<p data-testid="result" />} />
      <Route path="/exam" element={<p data-testid="list" />} />
    </Routes>,
    { route: "/exam/e1/kerjakan" },
  );
}

const saved = () => mocks.saveAnswer.mock.calls.map(([, draft]) => draft as AnswerDraft);
const press = (key: string, target: Element = document.body) => fireEvent.keyDown(target, { key });
const position = () => screen.getByText(/^Soal \d+ dari \d+$/).textContent;

/** Semua soal terjawab. */
const FULL: ExamState["answers"] = [
  { question_id: "q1", version: 1, value: "a1", doubtful: false },
  { question_id: "q2", version: 1, value: ["b1"], doubtful: false },
  { question_id: "q3", version: 1, value: { s1: true }, doubtful: false },
  { question_id: "q4", version: 1, value: { l1: 1 }, doubtful: false },
  { question_id: "q5", version: 1, value: "Esai", doubtful: false },
];

beforeEach(() => {
  window.scrollTo = vi.fn() as never;
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  });
  mocks.getPaper.mockImplementation(async () => paper());
  mocks.getExamState.mockImplementation(async () => state());
  mocks.saveAnswer.mockImplementation(async (_: string, draft: AnswerDraft) => ({
    applied: true,
    version: draft.version,
  }));
  mocks.submitExam.mockResolvedValue({ status: "selesai", final_score: null });
});
afterEach(() => {
  vi.useRealTimers();
  vi.resetAllMocks();
});

describe("halaman pengerjaan (STU-03; Q-149 a)", () => {
  it("menampilkan posisi, tipe soal, inisial, panel, dan jawaban tersimpan", async () => {
    mocks.getExamState.mockResolvedValue(
      state({ answers: [{ question_id: "q1", version: 3, value: "a2", doubtful: true }] }),
    );
    open();
    expect(await screen.findByText("Isi soal 1")).toBeTruthy();
    expect(position()).toBe("Soal 1 dari 5");
    expect(screen.getByText("Pilihan Ganda")).toBeTruthy();
    expect(screen.getByRole("img", { name: "Budi Santoso" }).textContent).toBe("BS");
    expect((screen.getByRole("radio", { name: /Dua/ }) as HTMLInputElement).checked).toBe(true);
    expect(
      screen.getByRole("button", { name: "Soal 1, ragu-ragu" }).getAttribute("aria-current"),
    ).toBe("step");
    expect(screen.getByRole("button", { name: "Soal 2, belum dijawab" })).toBeTruthy();
  });

  it("foto siswa dari paper; gagal dimuat → inisial", async () => {
    mocks.getPaper.mockResolvedValue(paper({ student: { name: "Ani", photo_url: "/foto" } }));
    open();
    const photo = await screen.findByRole("img", { name: "Foto Ani" });
    expect(photo.getAttribute("src")).toBe("/foto");
    fireEvent.error(photo);
    expect(screen.getByRole("img", { name: "Ani" }).textContent).toBe("A");
  });

  it("setiap tipe soal mengirim bentuk jawaban Q-145", async () => {
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    fireEvent.click(screen.getByRole("button", { name: "Soal 2, belum dijawab" }));
    expect(screen.getByText("Wacana Warna")).toBeTruthy();
    fireEvent.click(screen.getByRole("checkbox", { name: /Biru/ }));
    fireEvent.click(screen.getByRole("button", { name: "Soal 3, belum dijawab" }));
    expect(screen.queryByText("Wacana Warna")).toBeNull();
    fireEvent.click(
      within(screen.getByRole("radiogroup", { name: "Bumi bulat" })).getByLabelText("Salah"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Soal 4, belum dijawab" }));
    fireEvent.change(screen.getByRole("combobox", { name: "Bandung" }), { target: { value: "1" } });
    fireEvent.click(screen.getByRole("button", { name: "Soal 5, belum dijawab" }));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Uraian saya" } });
    // Pindah soal mengirim uraian tanpa menunggu 1 detik.
    fireEvent.click(screen.getByRole("button", { name: "Sebelumnya" }));
    expect(saved().map((d) => [d.question_id, d.value, d.version])).toEqual([
      ["q1", "a1", 1],
      ["q2", ["b2"], 1],
      ["q3", { s1: false }, 1],
      ["q4", { l1: 1 }, 1],
      ["q5", "Uraian saya", 1],
    ]);
    expect(await screen.findByText("Semua jawaban tersimpan")).toBeTruthy();
  });

  it("keyboard: panah pindah soal, A–E memilih, tidak aktif saat mengetik", async () => {
    open();
    const first = await screen.findByRole("radio", { name: /Satu/ });
    press("b");
    expect(saved().at(-1)?.value).toBe("a2");
    // Fokus di kotak radio: panah kanan pindah soal, bukan mengganti pilihan.
    press("ArrowRight", first);
    expect(position()).toBe("Soal 2 dari 5");
    press("a");
    press("b");
    await waitFor(() => expect(saved().at(-1)?.value).toEqual(["b1", "b2"]));
    press("ArrowLeft");
    expect(position()).toBe("Soal 1 dari 5");
    press("ArrowLeft");
    expect(position()).toBe("Soal 1 dari 5");
    fireEvent.click(screen.getByRole("button", { name: "Soal 5, belum dijawab" }));
    const count = saved().length;
    press("ArrowLeft", screen.getByRole("textbox"));
    press("a", screen.getByRole("textbox"));
    expect(position()).toBe("Soal 5 dari 5");
    expect(saved()).toHaveLength(count);
  });

  it("ragu-ragu tersimpan tanpa mengubah jawaban", async () => {
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Ragu-ragu" }));
    await waitFor(() =>
      expect(saved().at(-1)).toMatchObject({ value: "a1", doubtful: true, version: 2 }),
    );
    expect(screen.getByRole("button", { name: "Soal 1, ragu-ragu" })).toBeTruthy();
  });

  it("kiriman gagal: jumlah yang belum tersimpan tampil", async () => {
    mocks.saveAnswer.mockRejectedValue(new TypeError("offline"));
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("1 jawaban belum tersimpan");
  });
});

describe("selesai (Q-149 a)", () => {
  it("masih ada soal kosong atau ragu-ragu: jumlahnya disebut dan tidak dapat dikumpulkan", async () => {
    mocks.getExamState.mockResolvedValue(
      state({ answers: [{ question_id: "q1", version: 1, value: "a1", doubtful: true }] }),
    );
    open();
    await screen.findByText("Isi soal 1");
    expect(screen.queryByRole("button", { name: "Selesai" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Soal 5, belum dijawab" }));
    fireEvent.click(screen.getByRole("button", { name: "Selesai" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("4 soal belum dijawab.")).toBeTruthy();
    expect(within(dialog).getByText("1 soal masih ditandai ragu-ragu.")).toBeTruthy();
    const confirm = within(dialog).getByRole("button", { name: "Ya, Kumpulkan" });
    expect((confirm as HTMLButtonElement).disabled).toBe(true);
    press("ArrowLeft");
    expect(position()).toBe("Soal 5 dari 5");
    expect(mocks.submitExam).not.toHaveBeenCalled();
  });

  async function confirmFinish() {
    await screen.findByText("Isi soal 1");
    fireEvent.click(screen.getByRole("button", { name: "Soal 5, dijawab" }));
    fireEvent.click(screen.getByRole("button", { name: "Selesai" }));
    fireEvent.click(await screen.findByRole("button", { name: "Ya, Kumpulkan" }));
  }

  it("lengkap: submit lalu halaman hasil; diulang dengan kunci yang sama", async () => {
    mocks.getExamState.mockResolvedValue(state({ answers: FULL }));
    mocks.submitExam.mockRejectedValueOnce(fail(500, "internal_error"));
    open();
    await confirmFinish();
    const dialog = screen.getByRole("alertdialog");
    await within(dialog).findByRole("alert");
    fireEvent.click(within(dialog).getByRole("button", { name: "Ya, Kumpulkan" }));
    expect(await screen.findByTestId("result")).toBeTruthy();
    const keys = mocks.submitExam.mock.calls.map(([, key]) => key);
    expect(keys).toHaveLength(2);
    expect(new Set(keys).size).toBe(1);
  });

  it("jawaban belum terkirim: tidak submit", async () => {
    mocks.getExamState.mockResolvedValue(state({ answers: FULL }));
    mocks.saveAnswer.mockRejectedValue(new TypeError("offline"));
    mocks.syncAnswers.mockRejectedValue(new TypeError("offline"));
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Dua/ }));
    await confirmFinish();
    const dialog = screen.getByRole("alertdialog");
    expect((await within(dialog).findByRole("alert")).textContent).toContain("belum tersimpan");
    expect(mocks.submitExam).not.toHaveBeenCalled();
  });
});

describe("waktu dan status dari server (FE §11.2; PRD 6.6)", () => {
  const advance = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

  it("jam perangkat maju 1 jam: sisa waktu tetap mengikuti server", async () => {
    vi.useFakeTimers();
    // Jam perangkat salah sejak awal: server 1 jam di belakang perangkat.
    const server = () => Date.now() - 60 * MINUTE;
    const deadline = new Date(server() + 30 * MINUTE).toISOString();
    const reply = () => state({ deadline, server_now: new Date(server()).toISOString() });
    mocks.getExamState.mockImplementation(async () => reply());
    open();
    await advance(0);
    expect(screen.getByRole("timer").textContent).toBe("30:00");
    await advance(10_000);
    expect(screen.getByRole("timer").textContent).toBe("29:50");

    // Jam perangkat dimajukan 1 jam lagi di tengah ujian; `performance.now()` tidak ikut berubah.
    mocks.getExamState.mockReturnValue(new Promise(() => undefined));
    vi.setSystemTime(Date.now() + 60 * MINUTE);
    await advance(5_000);
    expect(screen.getByRole("timer").textContent).toBe("29:45");
    // Waktu server diambil ulang begitu jam perangkat melompat.
    expect(mocks.getExamState).toHaveBeenCalledTimes(2);
    expect(mocks.submitExam).not.toHaveBeenCalled();
  });

  it("waktu habis: jawaban tertunda dikirim, lalu dikumpulkan walau belum lengkap", async () => {
    vi.useFakeTimers();
    const deadline = new Date(Date.now() + 3_000).toISOString();
    mocks.getExamState.mockImplementation(async () =>
      state({ deadline, server_now: new Date().toISOString() }),
    );
    mocks.syncAnswers.mockImplementation(async (_: string, drafts: AnswerDraft[]) =>
      drafts.map((d) => ({ question_id: d.question_id, applied: true, version: d.version })),
    );
    open();
    await advance(0);
    fireEvent.click(screen.getByRole("button", { name: "Soal 5, belum dijawab" }));
    await advance(2_500);
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Belum selesai" } });
    await advance(1_000);
    expect(mocks.syncAnswers.mock.calls[0]?.[1]).toMatchObject([{ value: "Belum selesai" }]);
    expect(mocks.submitExam).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("result")).toBeTruthy();
  });

  it("tenggat sudah diperpanjang di server: tidak dikumpulkan", async () => {
    vi.useFakeTimers();
    let minutes = 1;
    const start = Date.now();
    mocks.getExamState.mockImplementation(async () =>
      state({
        deadline: new Date(start + minutes * MINUTE).toISOString(),
        server_now: new Date().toISOString(),
      }),
    );
    open();
    await advance(0);
    minutes = 11;
    await advance(MINUTE);
    await advance(500);
    expect(mocks.submitExam).not.toHaveBeenCalled();
    expect(screen.getByRole("timer").textContent).toBe("10:00");
  });

  it("waktu habis saat koneksi putus: dicoba lagi tiap 10 detik dengan kunci yang sama", async () => {
    vi.useFakeTimers();
    const deadline = new Date(Date.now() + 1_000).toISOString();
    mocks.getExamState.mockResolvedValue(state({ deadline }));
    mocks.submitExam.mockRejectedValueOnce(new TypeError("offline"));
    open();
    await advance(1_500);
    expect(screen.getByRole("alertdialog", { name: "Waktu habis" })).toBeTruthy();
    expect(screen.getByText(/dicoba lagi otomatis/)).toBeTruthy();
    await advance(10_000);
    expect(screen.getByTestId("result")).toBeTruthy();
    const keys = mocks.submitExam.mock.calls.map(([, key]) => key);
    expect(new Set(keys).size).toBe(1);
  });

  it("server menolak jawaban karena waktu habis: langsung dikumpulkan", async () => {
    mocks.saveAnswer.mockRejectedValue(fail(409, "time_over"));
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    expect(await screen.findByTestId("result")).toBeTruthy();
    expect(mocks.submitExam).toHaveBeenCalledTimes(1);
  });

  it("batas pengumpulan lewat: pesan dan jalan kembali ke daftar", async () => {
    mocks.saveAnswer.mockRejectedValue(fail(409, "time_over"));
    mocks.submitExam.mockRejectedValue(fail(409, "time_over"));
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    expect(await screen.findByText(/Batas waktu pengumpulan sudah lewat/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Kembali ke daftar" }));
    expect(await screen.findByTestId("list")).toBeTruthy();
  });

  it.each([
    ["diblokir", "list"],
    ["terjadwal", "list"],
    ["selesai", "result"],
  ])("status %s → %s, saat dibuka dan saat menyimpan", async (status, target) => {
    mocks.getPaper.mockRejectedValue(fail(409, "invalid_transition", { status }));
    mocks.getExamState.mockResolvedValue(state({ status }));
    const { unmount } = open();
    expect(await screen.findByTestId(target)).toBeTruthy();
    unmount();

    mocks.getPaper.mockResolvedValue(paper());
    mocks.getExamState.mockResolvedValue(state());
    mocks.saveAnswer.mockRejectedValue(fail(409, "invalid_transition", { status }));
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    expect(await screen.findByTestId(target)).toBeTruthy();
    expect(mocks.submitExam).not.toHaveBeenCalled();
  });
});
