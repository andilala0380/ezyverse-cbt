import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";

import MasterDataPage from "./MasterDataPage";

const api = vi.hoisted(() => {
  const crud = () => ({ list: vi.fn(), create: vi.fn(), update: vi.fn(), remove: vi.fn() });
  return {
    academicYears: crud(),
    classes: crud(),
    subjects: crud(),
    examTypes: crud(),
    sessionSlots: crud(),
    rooms: crud(),
  };
});
vi.mock("../api", () => api);

const subject = (id: string, code: string, name: string) => ({
  id,
  code,
  name,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
});

const year = (id: string, name: string, isActive: boolean) => ({
  id,
  name,
  start_date: "2026-07-01",
  end_date: "2027-06-30",
  is_active: isActive,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
});

const SUBJECTS = [
  subject("s1", "MTK", "Matematika"),
  subject("s2", "BIN", "Bahasa Indonesia"),
  subject("s3", "FIS", "Fisika"),
];

function grant(...permissions: string[]) {
  act(() => useSession.getState().setPermissions(permissions));
}

const bodyRows = () => screen.getAllByRole("row").slice(1);

afterEach(() => {
  act(() => useSession.getState().clear());
  vi.clearAllMocks();
});

describe("MasterDataPage (PRD 6.3, MST-10, Q-138)", () => {
  it("enam tab; tab dari ?tab=; tanpa master:manage tidak ada tombol ubah", async () => {
    grant("master:view");
    api.subjects.list.mockResolvedValue(SUBJECTS);
    renderWithProviders(<MasterDataPage />, { route: "/admin/master?tab=subjects" });
    expect(screen.getAllByRole("tab").map((tab) => tab.textContent)).toEqual([
      "Tahun Ajaran",
      "Kelas",
      "Mata Pelajaran",
      "Jenis Ujian",
      "Sesi",
      "Ruang",
    ]);
    expect(await screen.findByText("Matematika")).toBeTruthy();
    expect(api.academicYears.list).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Tambah" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Pilih Banyak" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Aksi untuk/ })).toBeNull();
  });

  it("pencarian di browser menyaring daftar utuh", async () => {
    grant("master:view");
    api.subjects.list.mockResolvedValue(SUBJECTS);
    renderWithProviders(<MasterDataPage />, { route: "/admin/master?tab=subjects" });
    await screen.findByText("Matematika");
    fireEvent.change(screen.getByRole("searchbox", { name: "Cari mata pelajaran" }), {
      target: { value: "fis" },
    });
    expect(bodyRows()).toHaveLength(1);
    expect(screen.getByText("Fisika")).toBeTruthy();
    fireEvent.change(screen.getByRole("searchbox", { name: "Cari mata pelajaran" }), {
      target: { value: "kimia" },
    });
    expect(screen.getByText("Tidak ada data yang cocok dengan pencarian.")).toBeTruthy();
  });

  it("hapus massal: konfirmasi kedua, lalu hasil processed dan skipped beserta alasan", async () => {
    grant("master:view", "master:manage");
    api.subjects.list.mockResolvedValue(SUBJECTS);
    api.subjects.remove.mockImplementation(async (id: string) => {
      if (id === "s2") {
        throw new ApiError(404, {
          code: "not_found",
          message: "Data tidak ditemukan.",
          details: {},
        });
      }
    });
    renderWithProviders(<MasterDataPage />, { route: "/admin/master?tab=subjects" });
    await screen.findByText("Matematika");

    fireEvent.click(screen.getByRole("button", { name: "Pilih Banyak" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Pilih MTK · Matematika" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Pilih BIN · Bahasa Indonesia" }));
    fireEvent.click(screen.getByRole("button", { name: "Hapus terpilih" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Hapus 2 data?" });
    const list = within(dialog).getByRole("list", { name: "Data terpilih" });
    expect(
      within(list)
        .getAllByRole("listitem")
        .map((item) => item.textContent),
    ).toEqual(["MTK · Matematika", "BIN · Bahasa Indonesia"]);
    const confirm = within(dialog).getByRole<HTMLButtonElement>("button", { name: "Hapus" });
    expect(confirm.disabled).toBe(true);
    fireEvent.click(within(dialog).getByRole("checkbox"));
    expect(confirm.disabled).toBe(false);
    fireEvent.click(confirm);

    const result = await screen.findByRole("alertdialog", { name: "Hasil penghapusan" });
    expect(within(result).getByText("1 dihapus, 1 dilewati.")).toBeTruthy();
    const skipped = within(result).getByRole("list", { name: "Data yang dilewati" });
    expect(within(skipped).getByText("BIN · Bahasa Indonesia")).toBeTruthy();
    expect(within(skipped).getByText("Data tidak ditemukan.")).toBeTruthy();
    expect(api.subjects.remove.mock.calls.map(([id]) => id)).toEqual(["s1", "s2"]);
    await waitFor(() => expect(api.subjects.list).toHaveBeenCalledTimes(2));
  });

  it("galat 422 dari server tampil di field form", async () => {
    grant("master:view", "master:manage");
    api.subjects.list.mockResolvedValue([]);
    api.subjects.create.mockRejectedValue(
      new ApiError(422, {
        code: "validation_failed",
        message: "Data tidak valid.",
        details: { fields: [{ field: "code", code: "duplicate" }] },
      }),
    );
    renderWithProviders(<MasterDataPage />, { route: "/admin/master?tab=subjects" });
    expect(await screen.findByText("Belum ada data.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Tambah" }));
    const dialog = await screen.findByRole("dialog", { name: "Tambah mata pelajaran" });
    fireEvent.change(within(dialog).getByLabelText(/Kode/), { target: { value: "MTK" } });
    fireEvent.change(within(dialog).getByLabelText(/Nama/), { target: { value: "Matematika" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Simpan" }));
    await waitFor(() =>
      expect(within(dialog).getByLabelText(/Kode/).getAttribute("aria-invalid")).toBe("true"),
    );
    expect(api.subjects.create).toHaveBeenCalledWith({ code: "MTK", name: "Matematika" });
  });

  it("tahun ajaran aktif tidak bisa dihapus; yang lain bisa dijadikan aktif", async () => {
    grant("master:view", "master:manage");
    api.academicYears.list.mockResolvedValue([
      year("y1", "2026/2027", true),
      year("y2", "2027/2028", false),
    ]);
    api.academicYears.update.mockResolvedValue(year("y2", "2027/2028", true));
    renderWithProviders(<MasterDataPage />, { route: "/admin/master" });
    await screen.findByText("2026/2027");
    expect(screen.getByText("Aktif")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Aksi untuk 2026/2027" }));
    let menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Jadikan aktif" })).toBeNull();
    expect(
      within(menu).getByRole("menuitem", { name: "Hapus" }).getAttribute("aria-disabled"),
    ).toBe("true");
    fireEvent.keyDown(menu, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());

    fireEvent.click(screen.getByRole("button", { name: "Aksi untuk 2027/2028" }));
    menu = await screen.findByRole("menu");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Jadikan aktif" }));
    await waitFor(() =>
      expect(api.academicYears.update).toHaveBeenCalledWith("y2", { is_active: true }),
    );
  });
});
