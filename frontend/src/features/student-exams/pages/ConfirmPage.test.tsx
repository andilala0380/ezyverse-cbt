import { fireEvent, screen, waitFor } from "@testing-library/react";
import { Route, Routes } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import { renderWithProviders } from "../../../test/render";
import type { StudentExam } from "../api";

import ConfirmPage from "./ConfirmPage";

const { listStudentExams, startExam } = vi.hoisted(() => ({
  listStudentExams: vi.fn(),
  startExam: vi.fn(),
}));
vi.mock("../api", () => ({ listStudentExams, startExam }));

const ZONE = "Asia/Jakarta";
const hours = (h: number) => new Date(Date.now() + h * 3_600_000).toISOString();

const EXAM: StudentExam = {
  id: "e1",
  title: "PSAT Bahasa Inggris",
  subject_name: "Bahasa Inggris",
  exam_type_name: "PSAT",
  duration_minutes: 90,
  question_count: 40,
  session_slot_name: "Sesi 1",
  starts_at: hours(-1),
  ends_at: hours(1),
  status: "terjadwal",
  final_score: null,
  token: "123456",
};

function fail(status: number, code: string, retryAfter: number | null = null) {
  return new ApiError(status, { code, message: "", details: {} } as never, retryAfter);
}

function renderConfirm() {
  listStudentExams.mockResolvedValue({ items: [EXAM], server_now: new Date().toISOString() });
  return renderWithProviders(
    <Routes>
      <Route path="/exam/:id/konfirmasi" element={<ConfirmPage timeZone={ZONE} />} />
      <Route path="/exam/:id/kerjakan" element={<p data-testid="work" />} />
      <Route path="/exam" element={<p data-testid="list" />} />
    </Routes>,
    { route: "/exam/e1/konfirmasi" },
  );
}

async function fillAndAgree(token: string) {
  const input = await screen.findByLabelText("Token ujian");
  fireEvent.change(input, { target: { value: token } });
  fireEvent.click(screen.getByRole("checkbox"));
  return input;
}

afterEach(() => vi.clearAllMocks());

describe("konfirmasi ujian (STU-02; Q-133 a)", () => {
  it("token tidak diisi otomatis; mulai aktif setelah token 6 digit dan setuju", async () => {
    startExam.mockResolvedValue({});
    renderConfirm();
    const input = await screen.findByLabelText("Token ujian");
    expect((input as HTMLInputElement).value).toBe("");
    expect(input.getAttribute("autocomplete")).toBe("off");
    expect(screen.getByText("Tata tertib ujian")).toBeTruthy();
    const start = screen.getByRole("button", { name: "Mulai Ujian" });
    expect((start as HTMLButtonElement).disabled).toBe(true);

    fireEvent.change(input, { target: { value: "12a34" } });
    expect((input as HTMLInputElement).value).toBe("1234");
    fireEvent.click(screen.getByRole("checkbox"));
    expect((start as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(input, { target: { value: "1234567" } });
    expect((input as HTMLInputElement).value).toBe("123456");
    expect((start as HTMLButtonElement).disabled).toBe(false);

    fireEvent.click(start);
    expect(await screen.findByTestId("work")).toBeTruthy();
    expect(startExam).toHaveBeenCalledWith("e1", "123456");
  });

  it("token salah: pesan galat dan isian dikosongkan", async () => {
    startExam.mockRejectedValue(fail(422, "token_invalid"));
    renderConfirm();
    const input = await fillAndAgree("654321");
    fireEvent.click(screen.getByRole("button", { name: "Mulai Ujian" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Token ujian salah.");
    expect((input as HTMLInputElement).value).toBe("");
  });

  it("429: hitung mundur dari Retry-After dan tombol nonaktif", async () => {
    startExam.mockRejectedValue(fail(429, "token_rate_limited", 90));
    renderConfirm();
    await fillAndAgree("654321");
    const start = screen.getByRole("button", { name: "Mulai Ujian" });
    fireEvent.click(start);
    expect((await screen.findByRole("alert")).textContent).toMatch(/Coba lagi dalam (90|89) detik/);
    expect((start as HTMLButtonElement).disabled).toBe(true);
  });

  it("409 exam_not_open: pesan dan kembali ke daftar", async () => {
    startExam.mockRejectedValue(fail(409, "exam_not_open"));
    renderConfirm();
    await fillAndAgree("123456");
    fireEvent.click(screen.getByRole("button", { name: "Mulai Ujian" }));
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Ujian belum dibuka atau sudah ditutup.",
    );
    await waitFor(() =>
      expect(
        (screen.getByRole("button", { name: "Mulai Ujian" }) as HTMLButtonElement).disabled,
      ).toBe(true),
    );
    fireEvent.click(screen.getByRole("link", { name: "Kembali ke daftar" }));
    expect(await screen.findByTestId("list")).toBeTruthy();
  });

  it("ujian yang tidak ada di daftar: pesan tidak ditemukan", async () => {
    listStudentExams.mockResolvedValue({ items: [], server_now: new Date().toISOString() });
    renderWithProviders(
      <Routes>
        <Route path="/exam/:id/konfirmasi" element={<ConfirmPage />} />
      </Routes>,
      { route: "/exam/zz/konfirmasi" },
    );
    expect((await screen.findByRole("alert")).textContent).toContain("Ujian tidak ditemukan.");
  });
});
