import "fake-indexeddb/auto";

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { createElement } from "react";
import { Link, Route, Routes } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { openLocalExam } from "@/shared/lib/offline";
import { RealtimeContext } from "@/shared/lib/realtime";
import { useSession } from "@/shared/lib/session";
import { finishSessionTasks } from "@/shared/lib/session-ending";

import { openRealtime } from "../../../test/realtime";
import { renderWithProviders } from "../../../test/render";
import { signIn } from "../../../test/session";
import {
  exitFullscreenByUser,
  leaveTab,
  mockWindow,
  returnToTab,
} from "../../../test/window-focus";
import {
  type AnswerDraft,
  type ExamState,
  listStudentExams,
  type Paper,
  type PaperQuestion,
} from "../api";
import { ProctorNotices } from "../proctor/ProctorNotices";
import { useStudentExams } from "../queries";

import WorkPage from "./WorkPage";

const mocks = vi.hoisted(() => ({
  getPaper: vi.fn(),
  getExamState: vi.fn(),
  saveAnswer: vi.fn(),
  syncAnswers: vi.fn(),
  submitExam: vi.fn(),
  reportViolation: vi.fn(),
  reportIndicator: vi.fn(),
  acknowledgeWarning: vi.fn(),
}));
vi.mock("../api", () => ({ ...mocks, listStudentExams: vi.fn(), startExam: vi.fn() }));
// Isi soal polos: chunk Markdown dan KaTeX diuji sendiri di `markdown-renderer.test.tsx`.
vi.mock("@/shared/ui/markdown-renderer", () => ({
  MarkdownRenderer: ({ children, media }: { children: string; media: Record<string, string> }) => (
    <span data-urls={Object.values(media).join(" ")}>
      {children}
      {children.startsWith("![Audio") ? createElement(AUDIO) : null}
    </span>
  ),
}));

const AUDIO = "audio";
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
    warnings: [],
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

const advance = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
/** Paper, state, lalu data di perangkat dimuat berurutan. */
const settle = async () => {
  await vi.dynamicImportSettled();
  for (let i = 0; i < 5; i++) await advance(1);
};
const accept = async (_: string, drafts: AnswerDraft[]) =>
  drafts.map((d) => ({ question_id: d.question_id, applied: true, version: d.version }));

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
  vi.unstubAllGlobals();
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

  it("A+ memperbesar soal dan wacana; tajuk dan panel nomor tetap (STU-08)", async () => {
    open();
    fireEvent.click(await screen.findByRole("button", { name: "Soal 2, belum dijawab" }));
    const area = screen.getByTestId("question-zoom");
    fireEvent.click(screen.getByRole("button", { name: /Perbesar soal/ }));
    expect(area.style.getPropertyValue("zoom")).toBe("1.1");
    expect(screen.getByText("Ukuran soal 110%")).toBeTruthy();
    for (const inside of ["Isi soal 2", "Isi wacana"]) {
      expect(area.contains(screen.getByText(inside))).toBe(true);
    }
    for (const outside of [position(), "PAS Matematika"]) {
      expect(area.contains(screen.getByText(outside ?? ""))).toBe(false);
    }
    expect(area.contains(screen.getByRole("button", { name: "Soal 3, belum dijawab" }))).toBe(
      false,
    );
    fireEvent.click(screen.getByRole("button", { name: /Ukuran soal normal/ }));
    expect(area.style.getPropertyValue("zoom")).toBe("1");
  });

  it("pindah soal menghentikan audio wacana yang sama (STU-09)", async () => {
    const paused: Element[] = [];
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(function (this: Element) {
      paused.push(this);
    });
    mocks.getPaper.mockResolvedValue(
      paper({
        questions: [question(1, { passage_id: "p1" }), question(2, { passage_id: "p1" })],
        passages: [{ id: "p1", title: "Dialog", content: "![Audio: Dialog](media:m1)" }],
      }),
    );
    const { container } = open();
    await screen.findByText("Dialog");
    const player = container.querySelector("audio");
    fireEvent.click(screen.getByRole("button", { name: "Berikutnya" }));
    expect(container.querySelector("audio")).toBe(player);
    expect(paused).toEqual([player]);
  });

  it("gambar soal, opsi, dan wacana diunduh saat dibuka; audio tidak (STU-07)", async () => {
    const request = vi.fn<typeof fetch>(async () => new Response("gambar"));
    vi.stubGlobal("fetch", request);
    URL.createObjectURL = () => "blob:gambar";
    URL.revokeObjectURL = () => undefined;
    const media = Object.fromEntries(
      ["m1", "m2", "m3", "m4"].map((id) => [id, `/media/${id}?sig=x`]),
    );
    mocks.getPaper.mockResolvedValue(
      paper({
        media,
        questions: [
          question(1, { content: "![Audio: Dialog](media:m4)" }),
          question(2, { options: [part("o", "![Peta](media:M2)")], passage_id: "p1" }),
          question(3, { content: "![Peta](media:m3) ![Hilang](media:m9)" }),
        ],
        passages: [{ id: "p1", title: "Wacana", content: '<img src="media:m1">' }],
      }),
    );
    const { container } = open();
    await waitFor(() =>
      expect(container.querySelector("[data-urls]")?.getAttribute("data-urls")).toBe(
        "blob:gambar blob:gambar blob:gambar /media/m4?sig=x",
      ),
    );
    expect(request.mock.calls.map(([url]) => url)).toEqual([media.m1, media.m2, media.m3]);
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

  it("kiriman gagal lebih dari 10 detik: pita dengan Kirim sekarang", async () => {
    vi.useFakeTimers();
    mocks.saveAnswer.mockRejectedValue(new TypeError("offline"));
    mocks.syncAnswers.mockRejectedValue(new TypeError("offline"));
    open();
    await settle();
    fireEvent.click(screen.getByRole("radio", { name: /Satu/ }));
    await advance(9_000);
    expect(screen.queryByText(/jawaban belum tersimpan/)).toBeNull();
    await advance(1_100);
    expect(screen.getByText("1 jawaban belum tersimpan di server.")).toBeTruthy();
    // Tanpa sesi, perangkat tidak dapat menyimpan: halaman tidak boleh ditutup.
    expect(screen.getByText(/Jangan tutup halaman ini/)).toBeTruthy();
    mocks.syncAnswers.mockImplementation(accept);
    fireEvent.click(screen.getByRole("button", { name: "Kirim sekarang" }));
    await advance(0);
    expect(screen.queryByText(/jawaban belum tersimpan/)).toBeNull();
    expect(screen.getByText("Semua jawaban tersimpan")).toBeTruthy();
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
    await screen.findByRole("alertdialog", { name: "Menunggu koneksi" });
    act(() => void window.dispatchEvent(new Event("online")));
    expect(await screen.findByTestId("result")).toBeTruthy();
    const keys = mocks.submitExam.mock.calls.map(([, key]) => key);
    expect(keys).toHaveLength(2);
    expect(new Set(keys).size).toBe(1);
  });

  it("server menolak submit: pesan tampil dan jawaban dapat diubah lagi", async () => {
    mocks.getExamState.mockResolvedValue(state({ answers: FULL }));
    mocks.submitExam.mockRejectedValue(fail(403, "forbidden"));
    open();
    await confirmFinish();
    const dialog = screen.getByRole("alertdialog", { name: "Kumpulkan ujian?" });
    await within(dialog).findByRole("alert");
    expect(mocks.submitExam).toHaveBeenCalledTimes(1);
  });

  it("jawaban belum terkirim: tidak submit, jawaban terkunci selama menunggu", async () => {
    mocks.getExamState.mockResolvedValue(state({ answers: FULL }));
    mocks.saveAnswer.mockRejectedValue(new TypeError("offline"));
    mocks.syncAnswers.mockRejectedValue(new TypeError("offline"));
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Dua/ }));
    await confirmFinish();
    await screen.findByRole("alertdialog", { name: "Menunggu koneksi" });
    press("ArrowLeft");
    expect(position()).toBe("Soal 5 dari 5");
    expect(mocks.submitExam).not.toHaveBeenCalled();
  });
});

describe("waktu dan status dari server (FE §11.2; PRD 6.6)", () => {
  it("jam perangkat maju 1 jam: sisa waktu tetap mengikuti server", async () => {
    vi.useFakeTimers();
    // Jam perangkat salah sejak awal: server 1 jam di belakang perangkat.
    const server = () => Date.now() - 60 * MINUTE;
    const deadline = new Date(server() + 30 * MINUTE).toISOString();
    const reply = () => state({ deadline, server_now: new Date(server()).toISOString() });
    mocks.getExamState.mockImplementation(async () => reply());
    open();
    await settle();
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
    mocks.syncAnswers.mockImplementation(accept);
    open();
    await settle();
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
    await settle();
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

describe("offline (STU-06; PRD 6.6, 10.5; Q-150 a, Q-151 a)", () => {
  const offline = () => {
    mocks.saveAnswer.mockRejectedValue(new TypeError("offline"));
    mocks.syncAnswers.mockRejectedValue(new TypeError("offline"));
    mocks.submitExam.mockRejectedValue(new TypeError("offline"));
  };
  const synced = () => mocks.syncAnswers.mock.calls.at(-1)?.[1] as AnswerDraft[];

  beforeEach(() => signIn("siswa-a"));
  afterEach(async () => {
    signIn("siswa-a");
    await (await openLocalExam("p", "e1"))?.clear();
    act(() => useSession.getState().clear());
  });

  it("halaman dimuat ulang saat offline: jawaban kembali dan terkirim", async () => {
    offline();
    const first = open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    await waitFor(async () =>
      expect((await openLocalExam("p", "e1"))?.pending).toMatchObject([{ value: "a1" }]),
    );
    first.unmount();

    open();
    const option = await screen.findByRole<HTMLInputElement>("radio", { name: /Satu/ });
    expect(option.checked).toBe(true);
    expect(await screen.findByText("1 jawaban belum tersimpan di server.")).toBeTruthy();
    expect(screen.getByText(/Jawaban aman di perangkat ini/)).toBeTruthy();
    mocks.syncAnswers.mockImplementation(accept);
    act(() => void window.dispatchEvent(new Event("online")));
    await waitFor(() => expect(synced()).toMatchObject([{ question_id: "q1", value: "a1" }]));
    await screen.findByText("Semua jawaban tersimpan");
    await waitFor(async () => expect((await openLocalExam("p", "e1"))?.pending).toEqual([]));
  });

  it("offline 5 menit lalu pulih: 10 jawaban tersimpan dalam 15 detik, yang lama tidak menimpa", async () => {
    // `setImmediate` tetap asli: dipakai fake-indexeddb.
    vi.useFakeTimers({
      toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date", "performance"],
    });
    const pass = async (ms: number) => {
      await advance(ms);
      for (let i = 0; i < 50; i++) await act(() => new Promise((done) => setImmediate(done)));
    };
    const list = Array.from({ length: 10 }, (_, i) =>
      question(i + 1, { options: [part(`a${i + 1}`, "Satu"), part(`b${i + 1}`, "Dua")] }),
    );
    mocks.getPaper.mockImplementation(async () => paper({ questions: list }));
    /** Isi di server; versi yang tidak lebih tinggi ditolak seperti `stale_write`. */
    const server = new Map([["q10", { version: 7, value: "dari perangkat lain" as unknown }]]);
    offline();
    open();
    await vi.dynamicImportSettled();
    for (let i = 0; i < 5; i++) await pass(1);
    for (let number = 1; number <= 10; number++) {
      fireEvent.click(screen.getByRole("button", { name: new RegExp(`^Soal ${number},`) }));
      fireEvent.click(screen.getByRole("radio", { name: /Satu/ }));
      fireEvent.click(screen.getByRole("radio", { name: /Dua/ }));
    }
    await pass(5 * MINUTE);
    expect(screen.getByText("10 jawaban belum tersimpan di server.")).toBeTruthy();

    mocks.syncAnswers.mockImplementation(async (_: string, drafts: AnswerDraft[]) =>
      drafts.map((draft) => {
        const held = server.get(draft.question_id);
        const applied = draft.version > (held?.version ?? 0);
        if (applied) server.set(draft.question_id, { version: draft.version, value: draft.value });
        const version = applied ? draft.version : (held?.version ?? 0);
        return { question_id: draft.question_id, applied, version };
      }),
    );
    act(() => void window.dispatchEvent(new Event("online")));
    await pass(0);
    await pass(15_000);
    expect(screen.getByText("Semua jawaban tersimpan")).toBeTruthy();
    expect([...server].filter(([, item]) => String(item.value).startsWith("b"))).toHaveLength(9);
    expect(server.get("q10")).toEqual({ version: 7, value: "dari perangkat lain" });
  });

  it("Selesai saat offline: dikirim setelah halaman dimuat ulang, dengan kunci yang sama", async () => {
    mocks.getExamState.mockResolvedValue(state({ answers: FULL }));
    offline();
    const first = open();
    fireEvent.click(await screen.findByRole("button", { name: "Soal 5, dijawab" }));
    fireEvent.click(screen.getByRole("button", { name: "Selesai" }));
    fireEvent.click(await screen.findByRole("button", { name: "Ya, Kumpulkan" }));
    await screen.findByRole("alertdialog", { name: "Menunggu koneksi" });
    const key = mocks.submitExam.mock.calls[0]?.[1];
    first.unmount();

    open();
    await screen.findByText(/dicoba lagi otomatis/);
    mocks.submitExam.mockResolvedValue({ status: "selesai", final_score: null });
    act(() => void window.dispatchEvent(new Event("online")));
    expect(await screen.findByTestId("result")).toBeTruthy();
    expect(mocks.submitExam.mock.calls.at(-1)?.[1]).toBe(key);
    // Data di perangkat dihapus begitu server menerima.
    const local = await openLocalExam("p", "e1");
    expect(local).toMatchObject({ pending: [], submitKey: null });
  });

  it("dikeluarkan pengawas: jawaban yang tertunda dikirim lebih dulu", async () => {
    open();
    fireEvent.click(await screen.findByRole("button", { name: "Soal 5, belum dijawab" }));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Belum sempat terkirim" } });
    mocks.syncAnswers.mockImplementation(accept);
    await act(finishSessionTasks);
    expect(synced()).toMatchObject([{ value: "Belum sempat terkirim" }]);
  });

  it("siswa lain masuk di komputer yang sama: jawaban tidak terkirim atas namanya", async () => {
    offline();
    const { unmount } = open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    await waitFor(() => expect(mocks.saveAnswer).toHaveBeenCalled());
    unmount();
    mocks.syncAnswers.mockClear();
    act(() => signIn("siswa-b"));
    act(() => void window.dispatchEvent(new Event("online")));
    await act(async () => undefined);
    expect(mocks.syncAnswers).not.toHaveBeenCalled();
    act(() => signIn("siswa-a"));
    expect((await openLocalExam("p", "e1"))?.pending).toMatchObject([{ value: "a1" }]);
  });

  it("sesi dicabut saat offline: dialog sesi berakhir, jawaban tetap di perangkat", async () => {
    mocks.saveAnswer.mockRejectedValue(fail(401, "session_revoked"));
    open();
    fireEvent.click(await screen.findByRole("radio", { name: /Satu/ }));
    await waitFor(() => expect(useSession.getState().ended).toBe("force_logout"));
    expect((await openLocalExam("p", "e1"))?.pending).toMatchObject([{ value: "a1" }]);
  });
});

describe("anti-cheat (AC-01, 02, 04, 05; FE §11.5; Q-152 a)", () => {
  const strikes = (count: number, status = "berlangsung") => ({
    recorded: true,
    strikes: count,
    strike_limit: 5,
    status,
  });
  const reported = () => mocks.reportViolation.mock.calls.map(([, body]) => body.type);
  const warning = () => screen.queryByRole("alertdialog", { name: "Peringatan pelanggaran" });

  beforeEach(() => {
    vi.useFakeTimers();
    mocks.reportViolation.mockResolvedValue(strikes(1));
    mocks.reportIndicator.mockResolvedValue({ recorded: true, count: 1 });
  });
  afterEach(() => vi.restoreAllMocks());

  it("pindah tab: satu peringatan dengan hitungan server, ditutup lewat Kembali", async () => {
    mockWindow();
    open();
    await settle();
    leaveTab();
    await advance(1_000);
    expect(reported()).toEqual(["tab_hidden"]);
    returnToTab();
    expect(warning()?.textContent).toContain("Pelanggaran ke-1 dari maksimal 5.");
    press("a");
    expect(mocks.saveAnswer).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Kembali" }));
    await advance(500);
    expect(warning()).toBeNull();
  });

  it("jawaban yang masih ditunda dikirim sebelum pelanggaran", async () => {
    mockWindow();
    const order: string[] = [];
    mocks.syncAnswers.mockImplementation(async (id: string, drafts: AnswerDraft[]) => {
      order.push("jawaban");
      return accept(id, drafts);
    });
    mocks.reportViolation.mockImplementation(async () => {
      order.push("pelanggaran");
      return strikes(1);
    });
    open();
    await settle();
    fireEvent.click(screen.getByRole("button", { name: "Soal 5, belum dijawab" }));
    leaveTab();
    await advance(900);
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Uraian" } });
    await advance(100);
    expect(order).toEqual(["jawaban", "pelanggaran"]);
  });

  it("mencapai batas: keluar ke daftar ujian", async () => {
    mockWindow();
    mocks.reportViolation.mockResolvedValue(strikes(5, "diblokir"));
    open();
    await settle();
    leaveTab();
    await advance(1_000);
    expect(screen.getByTestId("list")).toBeTruthy();
  });

  it("mencapai batas: daftar yang baru saja dimuat diambil lagi", async () => {
    mockWindow();
    const list = (status: string) =>
      ({ items: [{ id: "e1", status }], server_now: paper().server_now }) as never;
    vi.mocked(listStudentExams).mockResolvedValueOnce(list("berlangsung"));
    vi.mocked(listStudentExams).mockResolvedValue(list("diblokir"));
    mocks.reportViolation.mockResolvedValue(strikes(5, "diblokir"));
    function List() {
      return <Link to="/exam/e1/kerjakan">{useStudentExams().data?.items[0]?.status}</Link>;
    }
    const { client } = renderWithProviders(
      <Routes>
        <Route path="/exam" element={<List />} />
        <Route path="/exam/:id/kerjakan" element={<WorkPage title={SCHOOL} timeZone={ZONE} />} />
      </Routes>,
      { route: "/exam" },
    );
    // Sama dengan `providers.tsx`.
    client.setDefaultOptions({ queries: { retry: false, staleTime: 30_000 } });
    await settle();
    fireEvent.click(screen.getByRole("link", { name: "berlangsung" }));
    await settle();
    leaveTab();
    await advance(1_000);
    await settle();
    expect(screen.getByRole("link", { name: "diblokir" })).toBeTruthy();
  });

  it("offline: peringatan tanpa hitungan, dan laporan dikirim saat koneksi pulih", async () => {
    mockWindow();
    mocks.reportViolation.mockRejectedValue(new TypeError("offline"));
    open();
    await settle();
    leaveTab();
    await advance(1_000);
    expect(warning()?.textContent).toContain("Pelanggaran ini dicatat untuk pengawas.");
    mocks.reportViolation.mockResolvedValue(strikes(2));
    act(() => void window.dispatchEvent(new Event("online")));
    await advance(10);
    const ids = mocks.reportViolation.mock.calls.map(([, body]) => body.client_event_id);
    expect(new Set(ids).size).toBe(1);
    expect(warning()?.textContent).toContain("Pelanggaran ke-2 dari maksimal 5.");
  });

  it("dimuat ulang: soal tertutup sampai Lanjutkan Ujian, dan itu bukan pelanggaran", async () => {
    mockWindow({ fullscreen: true });
    open();
    await settle();
    expect(screen.queryByText("Isi soal 1")).toBeNull();
    expect(screen.getByRole("timer")).toBeTruthy();
    leaveTab();
    await advance(1_000);
    returnToTab();
    fireEvent.click(screen.getByRole("button", { name: "Lanjutkan Ujian" }));
    await advance(10);
    expect(document.fullscreenElement).not.toBeNull();
    expect(screen.getByText("Isi soal 1")).toBeTruthy();
    expect(reported()).toEqual([]);

    exitFullscreenByUser();
    await advance(1_000);
    expect(reported()).toEqual(["fullscreen_exit"]);
    fireEvent.click(screen.getByRole("button", { name: "Kembali" }));
    await advance(10);
    expect(document.fullscreenElement).not.toBeNull();
  });

  it("waktu habis selagi soal tertutup: tetap dikumpulkan", async () => {
    mockWindow({ fullscreen: true });
    const deadline = new Date(Date.now() + 5_000).toISOString();
    mocks.getPaper.mockImplementation(async () => paper({ deadline }));
    mocks.getExamState.mockImplementation(async () => state({ deadline }));
    open();
    await settle();
    expect(screen.getByRole("button", { name: "Lanjutkan Ujian" })).toBeTruthy();
    await advance(7_000);
    expect(mocks.submitExam).toHaveBeenCalledTimes(1);
  });

  it("sedang mengumpulkan: pindah tab tidak dihitung", async () => {
    mockWindow();
    mocks.getExamState.mockResolvedValue(state({ answers: FULL }));
    mocks.submitExam.mockRejectedValue(new TypeError("offline"));
    open();
    await settle();
    fireEvent.click(screen.getByRole("button", { name: "Soal 5, dijawab" }));
    fireEvent.click(screen.getByRole("button", { name: "Selesai" }));
    await advance(10);
    fireEvent.click(screen.getByRole("button", { name: "Ya, Kumpulkan" }));
    await advance(10);
    leaveTab();
    await advance(2_000);
    expect(reported()).toEqual([]);
    expect(warning()).toBeNull();
  });

  it("sesi berakhir: keluar layar penuh oleh aplikasi tidak dihitung", async () => {
    mockWindow();
    open();
    await settle();
    await act(async () => {
      exitFullscreenByUser();
      await finishSessionTasks();
    });
    await advance(2_000);
    expect(reported()).toEqual([]);
  });
});

describe("tindakan pengawas (STU-10, 11; AC-05; ADR-0028, ADR-0029)", () => {
  const TEXT = "Fokus pada layar ujian Anda.";
  const warnings = [{ id: "w1", message: TEXT, sent_at: "2026-12-30T01:05:00Z" }];

  async function openLive() {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const realtime = await openRealtime();
    renderWithProviders(
      <RealtimeContext value={realtime.ws}>
        <ProctorNotices timeZone={ZONE}>
          <Routes>
            <Route
              path="/exam/:id/kerjakan"
              element={<WorkPage title={SCHOOL} timeZone={ZONE} />}
            />
            <Route path="/exam/:id/hasil" element={<p data-testid="result" />} />
            <Route path="/exam" element={<p data-testid="list" />} />
          </Routes>
        </ProctorNotices>
      </RealtimeContext>,
      { route: "/exam/e1/kerjakan" },
    );
    await settle();
    return realtime;
  }
  const minutesLeft = () => {
    const timer = screen.getByRole("timer", { hidden: true });
    const [seconds = 0, minutes = 0, hours = 0] = (timer.textContent ?? "")
      .split(":")
      .reverse()
      .map(Number);
    return Math.round(hours * 60 + minutes + seconds / 60);
  };
  const extend = (minutes: number) => {
    const deadline = new Date(Date.now() + (90 + minutes) * MINUTE).toISOString();
    mocks.getExamState.mockImplementation(async () => state({ deadline }));
  };
  const data = (over: object = {}) => ({ exam_id: "e1", minutes: 15, reason: "", ...over });

  it("tambah waktu: sisa waktu berubah tanpa muat ulang, dengan alasannya", async () => {
    const { emit } = await openLive();
    expect(minutesLeft()).toBe(90);
    extend(15);
    await emit("time_extension", data({ reason: "Listrik padam" }));
    await settle();
    expect(minutesLeft()).toBe(105);
    const notice = screen.getByText("Waktu ujian Anda ditambah 15 menit oleh pengawas.")
      .parentElement?.parentElement as HTMLElement;
    expect(notice.textContent).toContain("Alasan: Listrik padam");
    fireEvent.click(within(notice).getByRole("button", { name: "Tutup" }));
    expect(screen.queryByText(/ditambah 15 menit/)).toBeNull();
    expect(mocks.getPaper).toHaveBeenCalledTimes(1);
  });

  it("tenggat tidak berubah, atau ujian lain: tanpa pemberitahuan", async () => {
    const fixed = state();
    mocks.getExamState.mockResolvedValue(fixed);
    const { emit } = await openLive();
    const loads = mocks.getExamState.mock.calls.length;
    await emit("time_extension", data({ exam_id: "e2" }));
    await settle();
    expect(mocks.getExamState).toHaveBeenCalledTimes(loads);
    await emit("time_extension", data());
    await settle();
    expect(mocks.getExamState).toHaveBeenCalledTimes(loads + 1);
    expect(screen.queryByText(/ditambah/)).toBeNull();
  });

  it("realtime sempat putus: tenggat dan teguran yang terlewat tetap sampai", async () => {
    const { last, sockets } = await openLive();
    const deadline = new Date(Date.now() + 100 * MINUTE).toISOString();
    mocks.getExamState.mockImplementation(async () => state({ deadline, warnings }));
    last().drop();
    await advance(1_000);
    expect(sockets).toHaveLength(2);
    await act(async () => last().open());
    await settle();
    expect(minutesLeft()).toBe(100);
    expect(screen.getByRole("alertdialog").textContent).toContain(TEXT);
  });

  it("teguran tampil lebih dulu, lalu peringatan pelanggaran; pintasan soal tertahan", async () => {
    mockWindow();
    mocks.reportViolation.mockResolvedValue({
      strikes: 1,
      strike_limit: 5,
      status: "berlangsung",
    });
    const { emit } = await openLive();
    leaveTab();
    await advance(1_500);
    returnToTab();
    await advance(10);
    expect(screen.getByRole("alertdialog").textContent).toContain("Peringatan pelanggaran");
    await emit("proctor_warning", { exam_id: "e1", ...warnings[0] });
    await advance(500);
    expect(screen.getAllByRole("alertdialog")).toHaveLength(1);
    expect(screen.getByRole("alertdialog").textContent).toContain(TEXT);
    press("ArrowRight");
    expect(position()).toBe("Soal 1 dari 5");
    fireEvent.click(screen.getByRole("button", { name: "Saya Mengerti" }));
    await advance(500);
    expect(screen.getByRole("alertdialog").textContent).toContain("Peringatan pelanggaran");
  });

  it("paksa kumpul: halaman hasil, dan jawaban berikutnya tidak dikirim", async () => {
    const { emit } = await openLive();
    await emit("force_submitted", { exam_id: "e1" });
    await advance(10);
    expect(screen.getByTestId("result")).toBeTruthy();
    expect(mocks.submitExam).not.toHaveBeenCalled();
    expect(screen.getByRole("alertdialog").textContent).toContain("Ujian dikumpulkan");
  });
});
