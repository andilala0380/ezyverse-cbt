import "fake-indexeddb/auto";

import { screen, waitFor } from "@testing-library/react";
import { Route, Routes } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { hasLocalExam, openLocalExam } from "@/shared/lib/offline";

import { renderWithProviders } from "../../../test/render";
import { signIn } from "../../../test/session";
import type { StudentExam } from "../api";

import ExamListPage from "./ExamListPage";
import ResultPage from "./ResultPage";

const { listStudentExams } = vi.hoisted(() => ({ listStudentExams: vi.fn() }));
vi.mock("../api", () => ({ listStudentExams }));

function serve(over: Partial<StudentExam>) {
  const now = new Date().toISOString();
  const exam: StudentExam = {
    id: "e1",
    title: "PAS Matematika",
    subject_name: "Matematika",
    exam_type_name: "PAS",
    duration_minutes: 90,
    question_count: 40,
    session_slot_name: "Sesi 1",
    starts_at: now,
    ends_at: now,
    status: "selesai",
    final_score: null,
    token: null,
    ...over,
  };
  listStudentExams.mockResolvedValue({ items: [exam], server_now: now });
}

function open() {
  return renderWithProviders(
    <Routes>
      <Route path="/exam/:id/hasil" element={<ResultPage />} />
      <Route path="/exam" element={<p data-testid="list" />} />
    </Routes>,
    { route: "/exam/e1/hasil" },
  );
}

afterEach(() => vi.clearAllMocks());

describe("halaman hasil (STU-12; Q-149 a)", () => {
  it("nilai dari server tampil dua desimal dengan keterangan dapat berubah", async () => {
    serve({ final_score: 66.666_666 });
    open();
    expect(await screen.findByText("66,67")).toBeTruthy();
    expect(screen.getByText("Nilai dapat berubah setelah soal uraian dikoreksi.")).toBeTruthy();
  });

  it("nilai 0 tetap tampil sebagai nilai", async () => {
    serve({ final_score: 0 });
    open();
    expect(await screen.findByText("0,00")).toBeTruthy();
  });

  it("server tidak mengirim nilai: tidak ada nilai di halaman maupun kartu", async () => {
    serve({ final_score: null });
    open();
    expect(await screen.findByText("Nilai tidak ditampilkan. Tanyakan kepada guru.")).toBeTruthy();
    expect(screen.queryByText("Nilai")).toBeNull();
    expect(screen.queryByText(/dapat berubah/)).toBeNull();
  });

  it("sisa data ujian di perangkat dihapus (Q-150 a)", async () => {
    signIn("siswa-a");
    await openLocalExam("p1", "e1");
    expect(await hasLocalExam()).toBe(true);
    serve({ status: "selesai" });
    open();
    await waitFor(async () => expect(await hasLocalExam()).toBe(false));
  });

  it("belum dikumpulkan atau bukan peserta → daftar ujian", async () => {
    serve({ status: "berlangsung" });
    open();
    expect(await screen.findByTestId("list")).toBeTruthy();
  });

  it("kartu di daftar menampilkan nilai hanya bila server mengirimnya", async () => {
    serve({ final_score: 87.5 });
    const { unmount } = renderWithProviders(<ExamListPage />);
    (await screen.findByRole("tab", { name: "Semua (1)" })).click();
    expect(await screen.findByText("87,50")).toBeTruthy();
    unmount();
    serve({ final_score: null });
    renderWithProviders(<ExamListPage />);
    (await screen.findByRole("tab", { name: "Semua (1)" })).click();
    expect(await screen.findByText("PAS Matematika")).toBeTruthy();
    expect(screen.queryByText("Nilai")).toBeNull();
  });
});
