import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { ME_KEY } from "@/shared/lib/me";
import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";
import type { Staff } from "../api";

import StaffPage from "./StaffPage";

const api = vi.hoisted(() => ({
  listStaff: vi.fn(),
  createStaff: vi.fn(),
  updateStaff: vi.fn(),
  deleteStaff: vi.fn(),
  importStaff: vi.fn(),
}));
vi.mock("../api", () => api);
const accounts = vi.hoisted(() => ({ unlockAccounts: vi.fn() }));
vi.mock("@/shared/lib/accounts", () => accounts);

const staff = (over: Partial<Staff> = {}): Staff => ({
  id: "u2",
  username: "budi",
  name: "Budi Santoso",
  role: "guru",
  status: "active",
  is_primary: false,
  login_locked: false,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
  ...over,
});

function open(items: Staff[], ...permissions: string[]) {
  api.listStaff.mockResolvedValue({ items, next_cursor: null });
  act(() => useSession.getState().setPermissions(["users:view", ...permissions]));
  const view = renderWithProviders(<StaffPage />);
  act(() => view.client.setQueryData(ME_KEY, { user: { id: "saya" } }));
  return view;
}

async function openMenu(name: string) {
  fireEvent.click(await screen.findByRole("button", { name: `Aksi untuk ${name}` }));
  return screen.findByRole("menu");
}

afterEach(() => {
  act(() => useSession.getState().clear());
  vi.resetAllMocks();
});

describe("StaffPage (MST-08, SET-05, Q-142, Q-144)", () => {
  it("akun tanpa nama tetap tampil; tanpa users:manage tidak ada tombol ubah", async () => {
    open([staff({ name: null, username: "admin", role: "admin_sekolah", is_primary: true })]);
    expect(await screen.findByText("Belum ada nama")).toBeTruthy();
    expect(screen.getByText("Admin utama")).toBeTruthy();
    expect(screen.getByText("Admin Sekolah")).toBeTruthy();
    for (const name of [/Tambah/, /Import/, /Pilih Banyak/, /Aksi untuk/]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
  });

  it("admin utama dan akun sendiri tidak dapat dinonaktifkan atau dihapus", async () => {
    open(
      [
        staff({ id: "utama", username: "admin", name: null, is_primary: true }),
        staff({ id: "saya", username: "saya", name: "Saya" }),
      ],
      "users:manage",
    );
    for (const name of ["admin", "Saya (saya)"]) {
      const menu = await openMenu(name);
      for (const item of ["Nonaktifkan", "Hapus"]) {
        expect(
          within(menu).getByRole("menuitem", { name: item }).getAttribute("aria-disabled"),
        ).toBe("true");
      }
      fireEvent.keyDown(menu, { key: "Escape" });
      await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    }
  });

  it("password buatan server tampil sekali dan tidak tersisa di cache", async () => {
    const { client } = open([], "users:manage");
    api.createStaff.mockResolvedValue({ ...staff(), generated_password: "rahasia-123" });
    await screen.findByText("Belum ada akun guru atau staf.");
    fireEvent.click(screen.getByRole("button", { name: "Tambah akun" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getByLabelText("Nama"), { target: { value: "Budi" } });
    fireEvent.change(within(dialog).getByLabelText("Username"), { target: { value: "budi" } });
    fireEvent.click(within(dialog).getByRole("combobox", { name: "Peran" }));
    await screen.findByRole("option", { name: "Guru" });
    // Admin Sekolah hanya ditawarkan kepada pemegang `access:manage`.
    expect(screen.queryByRole("option", { name: "Admin Sekolah" })).toBeNull();
    fireEvent.click(screen.getByRole("option", { name: "Guru" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Simpan" }));

    const shown = await screen.findByRole("alertdialog", { name: "Simpan password ini" });
    expect(within(shown).getByText("rahasia-123")).toBeTruthy();
    expect(api.createStaff).toHaveBeenCalledWith({
      username: "budi",
      name: "Budi",
      role: "guru",
      password: "",
    });
    fireEvent.click(within(shown).getByRole("button", { name: "Selesai" }));
    await waitFor(() => expect(screen.queryByText("rahasia-123")).toBeNull());
    const cached = [...client.getQueryCache().getAll(), ...client.getMutationCache().getAll()].map(
      (entry) => entry.state,
    );
    expect(JSON.stringify(cached)).not.toContain("rahasia-123");
  });

  it("password akun sendiri harus diketik; akun lain boleh dikosongkan", async () => {
    open([staff(), staff({ id: "saya", username: "saya", name: "Saya" })], "users:manage");
    let menu = await openMenu("Saya (saya)");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Ganti password" }));
    let dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Ganti password" }));
    expect(await within(dialog).findByText("Wajib diisi.")).toBeTruthy();
    expect(api.updateStaff).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Batal" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    api.updateStaff.mockResolvedValue({ ...staff(), generated_password: "baru-456" });
    menu = await openMenu("Budi Santoso (budi)");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Ganti password" }));
    dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Ganti password" }));
    expect(await screen.findByText("baru-456")).toBeTruthy();
    expect(api.updateStaff).toHaveBeenCalledWith("u2", { password: "" });
  });

  it("penolakan batasan menjelaskan sebabnya", async () => {
    open([staff({ role: "admin_sekolah" })], "users:manage", "access:manage");
    api.deleteStaff.mockRejectedValue(
      new ApiError(409, {
        code: "constraint_violation",
        message: "Perubahan ini melanggar aturan pembatasan peran.",
        details: { constraint: "cardinality_min_active" },
      }),
    );
    const menu = await openMenu("Budi Santoso (budi)");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Hapus" }));
    const dialog = await screen.findByRole("alertdialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "Hapus" }));
    expect(
      await within(dialog).findByText("Harus ada minimal satu Admin Sekolah yang aktif."),
    ).toBeTruthy();
  });

  it("Buka Kunci tanpa users:manage; penolakan server ditampilkan (AUTH-02, Q-181)", async () => {
    open(
      [staff(), staff({ id: "u3", username: "kepala", name: "Kepala", login_locked: true })],
      "accounts:unlock",
    );
    accounts.unlockAccounts.mockResolvedValue({
      processed: [],
      skipped: [{ id: "u3", reason: "forbidden" }],
    });
    const menu = await openMenu("Kepala (kepala)");
    expect(screen.queryByRole("button", { name: "Aksi untuk Budi Santoso (budi)" })).toBeNull();
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual(["Buka Kunci"]);
    fireEvent.click(items[0] as HTMLElement);
    const dialog = await screen.findByRole("alertdialog", { name: "Buka kunci Kepala (kepala)?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Buka Kunci" }));
    expect(await within(dialog).findByText("Anda tidak berwenang atas akun ini.")).toBeTruthy();
    expect(accounts.unlockAccounts).toHaveBeenCalledWith(["u3"]);
  });
});
