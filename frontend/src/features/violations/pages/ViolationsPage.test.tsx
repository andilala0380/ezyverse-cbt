import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";

import type { Entry } from "../api";
import ViolationsPage from "./ViolationsPage";

const api = vi.hoisted(() => ({
  listEntries: vi.fn(),
  exportEntries: vi.fn(),
  getExamTitle: vi.fn(),
  listClasses: vi.fn(),
  listStudents: vi.fn(),
}));
vi.mock("../api", () => api);
const downloadBlob = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/download", () => ({ downloadBlob }));

const ANI = { id: "s1", name: "Ani Lestari", nisn: "0012345678", class_name: "X-1" };
const RINA = { type: "staff", name: "Bu Rina" } as const;
const AT = "2026-12-31T01:15:02Z";
const base = { at: AT, student: ANI, actor: null };

const ENTRIES: Entry[] = [
  {
    ...base,
    id: "e1",
    kind: "violation",
    data: {
      type: "tab_hidden",
      occurred_at: AT,
      unblocked: { at: AT, by_name: "Pak Budi" },
      resolved: null,
    },
  },
  {
    ...base,
    id: "e2",
    kind: "focus_indicator",
    data: { type: "render_stalled", occurred_at: AT },
  },
  {
    ...base,
    id: "e3",
    actor: RINA,
    kind: "warning",
    data: { message: "Fokus pada layar.", acknowledged_at: null },
  },
  {
    ...base,
    id: "e4",
    actor: { type: "system" },
    kind: "force_submit",
    data: { previous_status: "diblokir", reason: "time_over" },
  },
  {
    ...base,
    id: "e5",
    student: null,
    actor: RINA,
    kind: "time_extension",
    data: { minutes: 10, reason: "Listrik padam", session_slot_name: "Sesi 1" },
  },
  {
    ...base,
    id: "e6",
    actor: RINA,
    kind: "device_request",
    data: {
      kind: "device_change",
      status: "rejected",
      device_label: "Chrome · HP",
      previous_device_label: "Chrome · Laptop",
      reason: "Bukan siswa ini",
      decided_at: AT,
      used_at: null,
    },
  },
];

const HISTORY = ["/admin/exams/x1/violations"];
const WIT = "Asia/Jayapura";

function setup(...permissions: string[]) {
  act(() => useSession.getState().setPermissions(["violations:view", ...permissions]));
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <MemoryRouter initialEntries={HISTORY}>
          <Routes>
            <Route path="/admin/exams/:id/violations" element={<ViolationsPage timeZone={WIT} />} />
          </Routes>
        </MemoryRouter>
      </I18nextProvider>
    </QueryClientProvider>,
  );
}

/** Teks sel tiap baris data. */
const table = () =>
  screen
    .getAllByRole("row")
    .slice(1)
    .map((row) =>
      within(row)
        .getAllByRole("cell")
        .map((cell) => cell.textContent),
    );
const lastFilter = () => api.listEntries.mock.lastCall?.[1] as object;
const toggle = (name: string) => fireEvent.click(screen.getByRole("button", { name }));

/** Membuka pilihan lewat tombolnya: 0 = kelas, 1 = peserta. */
async function choose(select: 0 | 1, option: string) {
  const triggers = screen.getAllByRole("button", { name: "Tampilkan pilihan" });
  fireEvent.click(triggers[select] as HTMLElement);
  fireEvent.click(await screen.findByRole("option", { name: option }));
}

beforeEach(() => {
  api.getExamTitle.mockResolvedValue("PAS Matematika");
  api.listEntries.mockResolvedValue({ items: ENTRIES, next_cursor: null });
  api.listClasses.mockResolvedValue([{ id: "k1", class_code: "X-1" }]);
  api.listStudents.mockResolvedValue({ items: [ANI], next_cursor: null });
});

afterEach(() => {
  act(() => useSession.getState().clear());
  vi.clearAllMocks();
});

describe("ViolationsPage (PRD AUD-01, Q-176)", () => {
  it("menampilkan keenam jenis kejadian dengan pelaku dan status di zona sekolah", async () => {
    setup();
    expect(await screen.findByText("PAS Matematika")).toBeTruthy();
    await screen.findByText("Fokus pada layar.");
    const time = "Kam, 31 Des 2026, 10.15";
    const who = "Ani LestariX-1 · 0012345678";
    expect(table()).toEqual([
      [
        time,
        who,
        "Pelanggaran",
        "Berpindah tab atau aplikasi",
        "–",
        `Blokir dibuka oleh Pak Budi (${time})`,
      ],
      [
        time,
        who,
        "Indikasi Fokus",
        "Tampilan ujian sempat berhenti",
        "–",
        "Indikasi, bukan strike",
      ],
      [time, who, "Teguran Pengawas", "Fokus pada layar.", "Bu Rina", "Belum dikonfirmasi peserta"],
      [
        time,
        who,
        "Paksa Kumpul",
        "Dikumpulkan otomatis karena waktu habis (saat diblokir)",
        "Sistem",
        "–",
      ],
      [
        time,
        "Semua peserta sesi",
        "Tambah Waktu",
        "+10 menit untuk semua peserta Sesi 1: Listrik padam",
        "Bu Rina",
        "–",
      ],
      [
        time,
        who,
        "Perangkat",
        "Pindah perangkat: Chrome · Laptop → Chrome · HP",
        "Bu Rina",
        `Ditolak (${time}): Bukan siswa ini`,
      ],
    ]);
  });

  it("saringan jenis, kelas, dan peserta dikirim ke server; ganti kelas melepas peserta", async () => {
    api.listClasses.mockResolvedValue([
      { id: "k1", class_code: "X-1" },
      { id: "k2", class_code: "X-2" },
    ]);
    setup();
    await screen.findByText("Fokus pada layar.");
    expect(lastFilter()).toEqual({ limit: 50 });
    toggle("Paksa Kumpul");
    toggle("Pelanggaran");
    await waitFor(() =>
      expect(lastFilter()).toEqual({ kind: "violation,force_submit", limit: 50 }),
    );
    toggle("Paksa Kumpul");
    await waitFor(() => expect(lastFilter()).toEqual({ kind: "violation", limit: 50 }));
    toggle("Pelanggaran");

    const student = screen.getByRole<HTMLInputElement>("combobox", { name: "Saring peserta" });
    expect(student.disabled).toBe(true);
    await choose(0, "X-1");
    await waitFor(() => expect(student.disabled).toBe(false));
    await choose(1, "Ani Lestari");
    await waitFor(() =>
      expect(lastFilter()).toEqual({ class_id: "k1", student_id: "s1", limit: 50 }),
    );
    await choose(0, "X-2");
    await waitFor(() => expect(lastFilter()).toEqual({ class_id: "k2", limit: 50 }));
    expect(student.value).toBe("");
  });

  it("nama di tabel menyaring peserta itu tanpa memilih kelas dahulu", async () => {
    setup();
    fireEvent.click(
      (
        await screen.findAllByRole("button", { name: "Tampilkan kejadian Ani Lestari saja" })
      )[0] as HTMLElement,
    );
    await waitFor(() => expect(lastFilter()).toEqual({ student_id: "s1", limit: 50 }));
    const student = screen.getByRole<HTMLInputElement>("combobox", { name: "Saring peserta" });
    expect(student.value).toBe("Ani Lestari");
  });

  it("ekspor memakai saringan aktif dan nama berkas dari server; galatnya tampil", async () => {
    const blob = new Blob(["xlsx"]);
    api.exportEntries.mockResolvedValueOnce({ name: "Laporan_Pelanggaran_PAS.xlsx", blob });
    setup("exports:create");
    await screen.findByText("Fokus pada layar.");
    toggle("Teguran Pengawas");
    toggle("Ekspor Excel");
    await waitFor(() =>
      expect(downloadBlob).toHaveBeenCalledWith("Laporan_Pelanggaran_PAS.xlsx", blob),
    );
    expect(api.exportEntries).toHaveBeenCalledWith("x1", { kind: "warning" });

    api.exportEntries.mockRejectedValueOnce(
      new ApiError(403, { code: "forbidden", message: "Tidak diizinkan.", details: {} }),
    );
    fireEvent.click(await screen.findByRole("button", { name: "Ekspor Excel" }));
    expect((await screen.findByRole("alert")).textContent).toBe("Tidak diizinkan.");
    expect(downloadBlob).toHaveBeenCalledTimes(1);
  });

  it("tanpa exports:create tidak ada tombol ekspor; daftar kosong tidak dapat diekspor", async () => {
    const { unmount } = setup();
    await screen.findByText("Fokus pada layar.");
    expect(screen.queryByRole("button", { name: "Ekspor Excel" })).toBeNull();
    unmount();

    api.listEntries.mockResolvedValue({ items: [], next_cursor: null });
    setup("exports:create");
    expect(await screen.findByText("Belum ada kejadian di ujian ini.")).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Ekspor Excel" }).disabled).toBe(
      true,
    );
    toggle("Pelanggaran");
    expect(await screen.findByText("Tidak ada kejadian yang cocok dengan saringan.")).toBeTruthy();
  });
});
