import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "../../../test/render";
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
