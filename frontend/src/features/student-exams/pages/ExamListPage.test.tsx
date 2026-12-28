import "fake-indexeddb/auto";

import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Route, Routes } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { hasLocalExam, openLocalExam } from "@/shared/lib/offline";
import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";
import { signIn } from "../../../test/session";
import type { StudentExam } from "../api";

import ExamListPage from "./ExamListPage";

const { listStudentExams } = vi.hoisted(() => ({ listStudentExams: vi.fn() }));
vi.mock("../api", () => ({ listStudentExams, startExam: vi.fn() }));

const ZONE = "Asia/Jakarta";
const hours = (h: number) => new Date(Date.now() + h * 3_600_000).toISOString();

function exam(over: Partial<StudentExam>): StudentExam {
  return {
    id: "e1",
    title: "PSAT",
    subject_name: "Bahasa Inggris",
    exam_type_name: "PSAT",
    duration_minutes: 90,
    question_count: 40,
    session_slot_name: "Sesi 1",
    starts_at: hours(-1),
    ends_at: hours(1),
    status: "terjadwal",
    final_score: null,
    token: null,
    ...over,
  };
}

function serve(items: StudentExam[]) {
  listStudentExams.mockResolvedValue({ items, server_now: new Date().toISOString() });
}

afterEach(() => vi.clearAllMocks());

describe("dashboard siswa (STU-01; Q-133 a)", () => {
  it("tab bawaan Akan Datang/Tersedia dengan jumlah per tab", async () => {
    serve([
      exam({ id: "buka", title: "Ujian Dibuka", token: "123456" }),
      exam({ id: "nanti", title: "Ujian Nanti", starts_at: hours(2), ends_at: hours(4) }),
      exam({ id: "blok", title: "Ujian Diblokir", status: "diblokir" }),
      exam({ id: "lewat", title: "Ujian Lewat", starts_at: hours(-4), ends_at: hours(-2) }),
      exam({ id: "beres", title: "Ujian Beres", status: "selesai" }),
    ]);
    renderWithProviders(<ExamListPage timeZone={ZONE} />);

    expect(
      (await screen.findByRole("tab", { name: "Akan Datang/Tersedia (2)" })).getAttribute(
        "aria-selected",
      ),
    ).toBe("true");
    expect(screen.getByRole("tab", { name: "Berlangsung (1)" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Selesai (1)" })).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Semua (5)" })).toBeTruthy();

    const open = screen.getByRole("article", { name: "Ujian Dibuka" });
    expect(within(open).getByText("123456").className).toContain("font-mono");
    expect(within(open).getByRole("link", { name: "Mulai" }).getAttribute("href")).toBe(
      "/exam/buka/konfirmasi",
    );
    const later = screen.getByRole("article", { name: "Ujian Nanti" });
    expect(within(later).queryByText("Token")).toBeNull();
    expect(
      (within(later).getByRole("button", { name: /^Dibuka / }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });

  it("lencana Diblokir di tab Berlangsung dan Terlewat hanya di Semua", async () => {
    serve([
      exam({ id: "blok", title: "Ujian Diblokir", status: "diblokir" }),
      exam({ id: "jalan", title: "Ujian Jalan", status: "berlangsung" }),
      exam({ id: "lewat", title: "Ujian Lewat", starts_at: hours(-4), ends_at: hours(-2) }),
    ]);
    renderWithProviders(<ExamListPage timeZone={ZONE} />);

    expect(await screen.findByText("Belum ada ujian yang akan datang.")).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "Berlangsung (2)" }));
    const blocked = await screen.findByRole("article", { name: "Ujian Diblokir" });
    expect(within(blocked).getByText("Diblokir")).toBeTruthy();
    expect(within(blocked).queryByRole("link")).toBeNull();
    const running = screen.getByRole("article", { name: "Ujian Jalan" });
    expect(within(running).getByRole("link", { name: "Lanjutkan" })).toBeTruthy();

    fireEvent.click(screen.getByRole("tab", { name: "Semua (3)" }));
    const missed = await screen.findByRole("article", { name: "Ujian Lewat" });
    expect(within(missed).getByText("Terlewat")).toBeTruthy();
    expect(within(missed).queryByRole("button")).toBeNull();
  });
});

describe("menunggu blokir dibuka (AC-05; Q-152 a)", () => {
  afterEach(() => vi.useRealTimers());

  it("dimuat ulang tiap 15 detik hanya selama ada ujian yang diblokir", async () => {
    vi.useFakeTimers();
    serve([exam({ status: "diblokir" })]);
    renderWithProviders(<ExamListPage timeZone={ZONE} />);
    await act(() => vi.advanceTimersByTimeAsync(14_000));
    expect(listStudentExams).toHaveBeenCalledTimes(1);
    serve([exam({ status: "berlangsung" })]);
    await act(() => vi.advanceTimersByTimeAsync(2_000));
    expect(listStudentExams).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("tab", { name: "Berlangsung (1)" })).toBeTruthy();
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(listStudentExams).toHaveBeenCalledTimes(2);
  });
});

describe("gambar ujian di perangkat (Q-153 a)", () => {
  afterEach(() => vi.unstubAllGlobals());

  it.each([
    ["berlangsung", 0],
    ["diblokir", 0],
    ["selesai", 1],
    ["terjadwal", 1],
  ])("ujian %s: penghapusan %i kali", async (status, times) => {
    const remove = vi.fn(async () => true);
    vi.stubGlobal("caches", { keys: async () => ["ezcbt-media-p1"], delete: remove });
    serve([exam({ title: "Ujian Media", status })]);
    renderWithProviders(<ExamListPage timeZone={ZONE} />, { route: "/exam" });
    await screen.findAllByRole("tab");
    await act(async () => void (await hasLocalExam()));
    expect(remove).toHaveBeenCalledTimes(times);
  });
});

describe("pengumpulan yang masih menunggu di perangkat (Q-150 a)", () => {
  const open = () =>
    renderWithProviders(
      <Routes>
        <Route path="/exam" element={<ExamListPage timeZone={ZONE} />} />
        <Route path="/exam/:id/kerjakan" element={<p data-testid="work" />} />
      </Routes>,
      { route: "/exam" },
    );

  beforeEach(() => signIn("siswa-a"));
  afterEach(async () => {
    await (await openLocalExam("p1", "antre"))?.clear();
    act(() => useSession.getState().clear());
  });

  it("ujian masih berlangsung → halaman pengerjaan dibuka sendiri, sekali saja", async () => {
    await (await openLocalExam("p1", "antre"))?.queueSubmit("kunci");
    serve([exam({ id: "antre", status: "berlangsung" })]);
    const first = open();
    expect(await screen.findByTestId("work")).toBeTruthy();
    first.unmount();

    // Siswa kembali ke daftar: tidak dilempar lagi ke halaman pengerjaan.
    open();
    expect(await screen.findByRole("tab", { name: "Berlangsung (1)" })).toBeTruthy();
    await act(async () => void (await hasLocalExam()));
    expect(screen.queryByTestId("work")).toBeNull();
  });

  it("ujian sudah dikumpulkan dari perangkat lain → data di sini dihapus", async () => {
    await (await openLocalExam("p1", "antre"))?.queueSubmit("kunci");
    serve([exam({ id: "antre", status: "selesai" })]);
    open();
    await waitFor(async () => expect(await hasLocalExam()).toBe(false));
    expect(screen.queryByTestId("work")).toBeNull();
  });
});
