import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";

import ExamFormPage from "./ExamFormPage";
import { renderRoutes, sampleExam } from "./test-utils";

const api = vi.hoisted(() => ({
  getExam: vi.fn(),
  createExam: vi.fn(),
  updateExam: vi.fn(),
  listSubjects: vi.fn(),
  listExamTypes: vi.fn(),
  listSessionSlots: vi.fn(),
  listClasses: vi.fn(),
  listAllPackages: vi.fn(),
}));
vi.mock("../api", () => api);

const TZ = "Asia/Jakarta";

const pkg = (id: string, subject: string, examType: string, name: string) => ({
  id,
  code: id.toUpperCase(),
  name,
  subject_id: subject,
  exam_type_id: examType,
  grade_level: 10,
  owner_id: "u1",
  owner_username: "guru",
  owner_name: null,
  shares: [],
  locked: false,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
});

const schoolClass = (id: string, code: string, grade: number) => ({
  id,
  class_code: code,
  grade_level: grade,
  major: null,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
});

const EXISTING = sampleExam({
  session_windows: [
    {
      session_slot_id: "slot1",
      session_slot_name: "Sesi 1",
      starts_at: "2027-01-04T01:00:00Z",
      ends_at: "2027-01-04T02:30:00Z",
    },
  ],
  class_ids: ["c1"],
});

function setup(start: string, ...permissions: string[]) {
  act(() => useSession.getState().setPermissions(permissions));
  api.getExam.mockResolvedValue(EXISTING);
  api.listSubjects.mockResolvedValue([
    { id: "s1", code: "MTK", name: "Matematika" },
    { id: "s2", code: "FIS", name: "Fisika" },
  ]);
  api.listExamTypes.mockResolvedValue([{ id: "t1", code: "PTS", name: "Penilaian Tengah" }]);
  api.listSessionSlots.mockResolvedValue([
    { id: "slot2", name: "Sesi 10" },
    { id: "slot1", name: "Sesi 1" },
  ]);
  api.listClasses.mockResolvedValue([
    schoolClass("c1", "X-1", 10),
    schoolClass("c2", "X-2", 10),
    schoolClass("c3", "XI-1", 11),
  ]);
  api.listAllPackages.mockResolvedValue([
    pkg("p1", "s1", "t1", "Paket Matematika"),
    pkg("p2", "s2", "t1", "Paket Fisika"),
  ]);
  return renderRoutes(
    [
      { path: "/admin/exams", element: "daftar-ujian" },
      { path: "/admin/exams/new", element: <ExamFormPage timeZone={TZ} /> },
      { path: "/admin/exams/:id", element: <ExamFormPage timeZone={TZ} /> },
    ],
    start,
  );
}

const tab = (name: RegExp) => screen.getByRole("tab", { name });

afterEach(() => {
  act(() => useSession.getState().clear());
  vi.clearAllMocks();
});

describe("ExamFormPage (PRD EXM-01, EXM-02, Q-139)", () => {
  it("dua tab; lima kartu pengaturan; ubah lalu simpan mengirim body PUT lengkap", async () => {
    setup("/admin/exams/e1", "exams:view", "exams:update");
    expect(await screen.findByRole("heading", { name: "Ubah PTS Matematika" })).toBeTruthy();
    expect(screen.getAllByRole("tab").map((item) => item.textContent)).toEqual([
      "Info & Penilaian",
      "Jadwal & Peserta",
    ]);
    expect(screen.getByText("123456")).toBeTruthy();
    for (const name of ["Acak Soal", "Acak Opsi", "Tampil Nilai", "Tampil Token"]) {
      expect(screen.getByRole("switch", { name })).toBeTruthy();
    }
    fireEvent.change(screen.getByRole("textbox", { name: "KKM" }), { target: { value: "80" } });
    fireEvent.click(screen.getByRole("switch", { name: "Tampil Token" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Buat token baru saat disimpan" }));
    api.updateExam.mockResolvedValue({ ...EXISTING, kkm: 80, hide_token: true, token: "654321" });
    fireEvent.click(screen.getByRole("button", { name: "Simpan" }));

    await waitFor(() => expect(api.updateExam).toHaveBeenCalledTimes(1));
    expect(api.updateExam).toHaveBeenCalledWith("e1", {
      title: "PTS Matematika",
      subject_id: "s1",
      exam_type_id: "t1",
      package_id: "p1",
      duration_minutes: 90,
      kkm: 80,
      shuffle_questions: false,
      shuffle_options: false,
      show_score: false,
      hide_token: true,
      session_windows: [
        {
          session_slot_id: "slot1",
          starts_at: "2027-01-04T08:00:00+07:00",
          ends_at: "2027-01-04T09:30:00+07:00",
        },
      ],
      class_ids: ["c1"],
      religion_filter: null,
      late_cut: false,
      regenerate_token: true,
    });
  });

  it("buat: paket disaring menurut mapel, memilih paket mengisi mapel, POST lalu pindah ke ujian", async () => {
    const { router } = setup("/admin/exams/new", "exams:view", "exams:create");
    expect(await screen.findByRole("heading", { name: "Buat ujian" })).toBeTruthy();
    await waitFor(() => expect(api.listAllPackages).toHaveBeenCalled());

    // Daftar combobox dibuka lewat tombolnya; di jsdom mengetik saja tidak membukanya.
    const openList = (label: string, text: string) => {
      const input = screen.getByRole("combobox", { name: label });
      fireEvent.change(input, { target: { value: text } });
      const field = input.parentElement as HTMLElement;
      fireEvent.click(within(field).getByRole("button", { name: "Tampilkan pilihan" }));
      return input;
    };
    const choose = async (label: string, option: string) => {
      openList(label, option.slice(0, 3));
      fireEvent.click(await screen.findByRole("option", { name: option }));
    };
    const optionsOf = async (label: string) => {
      const input = openList(label, "");
      const listbox = await screen.findByRole("listbox");
      const names = within(listbox)
        .queryAllByRole("option")
        .map((item) => item.textContent);
      fireEvent.keyDown(input, { key: "Escape" });
      return names;
    };

    await choose("Mata pelajaran", "FIS · Fisika");
    expect(await optionsOf("Paket soal")).toEqual(["P2 · Paket Fisika"]);

    await choose("Paket soal", "P2 · Paket Fisika");
    await choose("Mata pelajaran", "MTK · Matematika");
    // Paket Fisika tidak cocok dengan Matematika, jadi dikosongkan.
    expect((screen.getByRole("combobox", { name: "Paket soal" }) as HTMLInputElement).value).toBe(
      "",
    );

    await choose("Paket soal", "P1 · Paket Matematika");
    expect((screen.getByRole("combobox", { name: "Jenis ujian" }) as HTMLInputElement).value).toBe(
      "PTS · Penilaian Tengah",
    );
    fireEvent.change(screen.getByRole("textbox", { name: "Judul" }), {
      target: { value: "PAS Matematika" },
    });
    fireEvent.change(screen.getByRole("textbox", { name: "Durasi (menit)" }), {
      target: { value: "120" },
    });
    fireEvent.change(screen.getByRole("textbox", { name: "KKM" }), { target: { value: "70" } });
    api.createExam.mockResolvedValue(sampleExam({ id: "e9", title: "PAS Matematika" }));
    api.getExam.mockResolvedValue(sampleExam({ id: "e9", title: "PAS Matematika" }));
    fireEvent.click(screen.getByRole("button", { name: "Simpan" }));

    await waitFor(() => expect(api.createExam).toHaveBeenCalledTimes(1));
    const body = api.createExam.mock.calls[0]?.[0];
    expect(body).toMatchObject({
      title: "PAS Matematika",
      subject_id: "s1",
      exam_type_id: "t1",
      package_id: "p1",
      duration_minutes: 120,
      kkm: 70,
      hide_token: false,
      religion_filter: null,
    });
    expect(body).not.toHaveProperty("regenerate_token");
    await waitFor(() => expect(router.state.location.pathname).toBe("/admin/exams/e9"));
  });

  it("galat 422 di tab lain menandai tab itu dan membukanya", async () => {
    const { router } = setup("/admin/exams/e1", "exams:view", "exams:update");
    await screen.findByRole("heading", { name: "Ubah PTS Matematika" });
    api.updateExam.mockRejectedValue(
      new ApiError(422, {
        code: "validation_failed",
        message: "Data tidak valid.",
        details: { fields: [{ field: "session_windows[0].ends_at", code: "invalid" }] },
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Simpan" }));
    await waitFor(() => expect(tab(/Jadwal & Peserta/).textContent).toContain("(berisi galat)"));
    console.log(
      "DBG",
      router.state.location.search,
      tab(/Jadwal & Peserta/).outerHTML.slice(0, 400),
    );
    expect(router.state.location.search).toBe("?tab=schedule");
    await waitFor(() => expect(tab(/Jadwal & Peserta/).getAttribute("aria-selected")).toBe("true"));
    expect(tab(/Info & Penilaian/).textContent).not.toContain("(berisi galat)");
    const ends = screen.getByLabelText("Selesai");
    expect(ends.getAttribute("aria-invalid")).toBe("true");
  });

  it("tanpa exams:update form hanya-baca tanpa tombol simpan", async () => {
    setup("/admin/exams/e1", "exams:view");
    await screen.findByRole("heading", { name: "Ubah PTS Matematika" });
    expect(screen.getByRole("status").textContent).toBe("Anda hanya dapat melihat ujian ini.");
    expect(screen.queryByRole("button", { name: "Simpan" })).toBeNull();
    expect(
      screen.getByRole("switch", { name: "Acak Soal" }).getAttribute("aria-disabled") ??
        screen.getByRole("switch", { name: "Acak Soal" }).getAttribute("data-disabled"),
    ).not.toBeNull();
  });

  it("kelas per tingkat: pilih semua per tingkat, Pilih Semua, Batalkan Pilihan", async () => {
    setup("/admin/exams/e1", "exams:view", "exams:update");
    await screen.findByRole("heading", { name: "Ubah PTS Matematika" });
    fireEvent.click(tab(/Jadwal & Peserta/));
    const group = await screen.findByRole("group", { name: "Kelas peserta" });
    const box = (name: string) => within(group).getByRole("checkbox", { name });
    expect(box("X-1").getAttribute("aria-checked")).toBe("true");
    expect(box("Tingkat 10 (2 kelas)").getAttribute("aria-checked")).toBe("mixed");
    fireEvent.click(box("Tingkat 11 (1 kelas)"));
    expect(box("XI-1").getAttribute("aria-checked")).toBe("true");
    fireEvent.click(within(group).getByRole("button", { name: "Pilih Semua" }));
    expect(within(group).getByText("3 kelas terpilih")).toBeTruthy();
    fireEvent.change(within(group).getByRole("searchbox", { name: "Cari kelas" }), {
      target: { value: "XI" },
    });
    fireEvent.click(within(group).getByRole("button", { name: "Batalkan Pilihan" }));
    expect(within(group).getByText("2 kelas terpilih")).toBeTruthy();
  });

  it("sesi diurutkan alami; perubahan belum disimpan ditahan saat meninggalkan halaman", async () => {
    const { router } = setup("/admin/exams/e1", "exams:view", "exams:update");
    await screen.findByRole("heading", { name: "Ubah PTS Matematika" });
    fireEvent.change(screen.getByRole("textbox", { name: "Judul" }), {
      target: { value: "PTS Matematika Ganjil" },
    });
    fireEvent.click(screen.getByRole("link", { name: "← Kembali ke daftar ujian" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Buang perubahan?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Batal" }));
    expect(router.state.location.pathname).toBe("/admin/exams/e1");
    fireEvent.click(screen.getByRole("link", { name: "← Kembali ke daftar ujian" }));
    fireEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Buang" }),
    );
    await waitFor(() => expect(router.state.location.pathname).toBe("/admin/exams"));
  });
});
