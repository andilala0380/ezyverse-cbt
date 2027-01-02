import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";
import type { Student } from "../api";

import StudentsPage from "./StudentsPage";

const api = vi.hoisted(() => ({
  listStudents: vi.fn(),
  createStudent: vi.fn(),
  updateStudent: vi.fn(),
  deleteStudent: vi.fn(),
  importStudents: vi.fn(),
  importPhotos: vi.fn(),
  resetPasswords: vi.fn(),
  listClasses: vi.fn(),
  listSlots: vi.fn(),
  createSlot: vi.fn(),
}));
vi.mock("../api", () => api);
const accounts = vi.hoisted(() => ({ unlockAccounts: vi.fn() }));
vi.mock("@/shared/lib/accounts", () => accounts);

const TIMES = { created_at: "2026-12-01T00:00:00Z", updated_at: "2026-12-01T00:00:00Z" };

const student = (over: Partial<Student> = {}): Student => ({
  id: "p1",
  user_id: "u1",
  username: "ani",
  nisn: null,
  name: "Ani",
  religion: null,
  class_id: "c1",
  class_code: "X-IPA-1",
  session_slot_id: null,
  session_slot_name: null,
  room_id: null,
  room_name: null,
  status: "active",
  photo_url: null,
  login_locked: false,
  ...TIMES,
  ...over,
});

const slot = (id: string, name: string) => ({ id, name, capacity: null, ...TIMES });

const invalid = (field: string, code: string) =>
  new ApiError(422, {
    code: "validation_failed",
    message: "Data tidak valid.",
    details: { fields: [{ field, code }] },
  });

function open(students: Student[], ...permissions: string[]) {
  api.listStudents.mockResolvedValue({ items: students, next_cursor: null });
  act(() => useSession.getState().setPermissions(["master:view", ...permissions]));
  return renderWithProviders(<StudentsPage />);
}

const change = (label: RegExp | string, value: string) =>
  fireEvent.change(within(screen.getByRole("dialog")).getByLabelText(label), { target: { value } });

/** Buka daftar pilihan field form ke-`index` (0 = Kelas, 1 = Sesi, 2 = Ruang). */
function openChoices(index: number) {
  const buttons = within(screen.getByRole("dialog")).getAllByRole("button", {
    name: "Tampilkan pilihan",
  });
  fireEvent.click(buttons[index] as HTMLElement);
}

const save = () =>
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Simpan" }));

async function fillNewStudentWithRoom(room: string) {
  await screen.findByText("Belum ada siswa.");
  fireEvent.click(screen.getByRole("button", { name: "Tambah siswa" }));
  await screen.findByRole("dialog", { name: "Tambah siswa" });
  change("Nama", "Budi");
  change("Username", "budi");
  openChoices(0);
  fireEvent.click(await screen.findByRole("option", { name: "X-IPA-1" }));
  openChoices(2);
  change("Ruang", room);
  fireEvent.click(await screen.findByRole("option", { name: `Gunakan "${room}"` }));
}

beforeEach(() => {
  api.listClasses.mockResolvedValue([
    { id: "c1", class_code: "X-IPA-1", grade_level: 10, major: null, ...TIMES },
  ]);
  api.listSlots.mockImplementation((kind: string) =>
    Promise.resolve(kind === "rooms" ? [slot("r1", "Lab A")] : [slot("w1", "Sesi 1")]),
  );
});
afterEach(() => {
  act(() => useSession.getState().clear());
  vi.resetAllMocks();
});

describe("StudentsPage (MST-01, MST-05, MST-10, Q-144)", () => {
  it("menampilkan nama rujukan; tanpa master:manage tidak ada tombol ubah", async () => {
    open([student({ session_slot_name: "Sesi 1", room_name: "Lab Lama", status: "inactive" })]);
    expect(await screen.findByText("Ani")).toBeTruthy();
    for (const text of ["X-IPA-1", "Sesi 1", "Lab Lama", "Nonaktif"]) {
      expect(screen.getByText(text)).toBeTruthy();
    }
    for (const name of [/Tambah/, /Import/, /Pilih Banyak/, /Aksi untuk/]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
  });

  it("nilai lama di luar master tetap tampil dan tidak ikut dikirim", async () => {
    const old = student({ room_id: "hapus", room_name: "Lab Lama" });
    open([old], "master:manage");
    api.updateStudent.mockResolvedValue(old);
    fireEvent.click(await screen.findByRole("button", { name: "Aksi untuk Ani (ani)" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Ubah" }));
    const dialog = await screen.findByRole("dialog", { name: "Ubah Ani" });
    await waitFor(() =>
      expect(within(dialog).getByLabelText("Ruang")).toHaveProperty(
        "value",
        "Lab Lama (tidak ada di data master)",
      ),
    );
    change("Nama", "Ani Baru");
    save();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.updateStudent).toHaveBeenCalledWith("p1", { name: "Ani Baru" });
    expect(api.createSlot).not.toHaveBeenCalled();
  });

  it("ruang baru dibuat sekali walau siswa gagal disimpan pada percobaan pertama", async () => {
    open([], "master:manage");
    api.createSlot.mockResolvedValue(slot("r9", "Aula"));
    api.createStudent.mockRejectedValueOnce(invalid("username", "taken"));
    api.createStudent.mockResolvedValue(student());
    await fillNewStudentWithRoom("Aula");
    save();
    expect(await screen.findByText("Sudah dipakai.")).toBeTruthy();
    expect(within(screen.getByRole("dialog")).getByLabelText("Ruang")).toHaveProperty(
      "value",
      "Aula",
    );
    change("Username", "budi2");
    save();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.createSlot.mock.calls).toEqual([["rooms", "Aula"]]);
    expect(api.createStudent.mock.calls.map(([body]) => [body.username, body.room_id])).toEqual([
      ["budi", "r9"],
      ["budi2", "r9"],
    ]);
  });

  it("ruang yang lebih dulu dibuat orang lain dipakai, bukan ditolak", async () => {
    open([], "master:manage");
    api.createSlot.mockRejectedValue(invalid("name", "taken"));
    api.createStudent.mockResolvedValue(student());
    await fillNewStudentWithRoom("Aula");
    api.listSlots.mockResolvedValue([slot("r1", "Lab A"), slot("r7", "AULA")]);
    save();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.createStudent).toHaveBeenCalledWith(
      expect.objectContaining({ room_id: "r7", class_id: "c1", password: null }),
    );
  });

  it("aktifkan massal: siswa terblokir dilewati beserta alasannya", async () => {
    open(
      [
        student({ status: "inactive" }),
        student({ id: "p2", username: "budi", name: "Budi", status: "blocked_violation" }),
      ],
      "master:manage",
    );
    api.updateStudent.mockResolvedValue(student());
    await screen.findByText("Ani");
    fireEvent.click(screen.getByRole("button", { name: "Pilih Banyak" }));
    fireEvent.click(screen.getByRole("checkbox", { name: /Pilih semua hasil/ }));
    fireEvent.click(screen.getByRole("button", { name: "Aktifkan" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aktifkan 2 akun?" });
    fireEvent.click(within(dialog).getByRole("checkbox"));
    fireEvent.click(within(dialog).getByRole("button", { name: "Aktifkan" }));
    const result = await screen.findByRole("alertdialog", { name: "Hasil aksi" });
    expect(within(result).getByText("1 berhasil, 1 dilewati.")).toBeTruthy();
    expect(within(result).getByText("Budi (budi)")).toBeTruthy();
    expect(within(result).getByText(/diblokir karena pelanggaran/)).toBeTruthy();
    expect(api.updateStudent.mock.calls).toEqual([["p1", { is_active: true }]]);
  });

  it("pencarian dan mode Semua dikirim ke server dengan limit 100", async () => {
    open([student()]);
    await screen.findByText("Ani");
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: " an " } });
    await waitFor(() =>
      expect(api.listStudents).toHaveBeenLastCalledWith(
        expect.objectContaining({ q: "an", limit: 50 }),
      ),
    );
    api.listStudents.mockImplementation(({ cursor }: { cursor?: string }) =>
      Promise.resolve(
        cursor
          ? { items: [student({ id: "p2", name: "Anton" })], next_cursor: null }
          : { items: [student()], next_cursor: "k2" },
      ),
    );
    fireEvent.click(screen.getByRole("combobox", { name: "Baris per halaman" }));
    const all = await screen.findByRole("option", { name: "Semua" });
    // `Select` hanya menerima klik pada opsi yang sedang disorot.
    fireEvent.mouseMove(all);
    await waitFor(() => expect(all.hasAttribute("data-highlighted")).toBe(true));
    fireEvent.click(all);
    expect(await screen.findByText("Anton")).toBeTruthy();
    expect(api.listStudents.mock.calls.slice(-2).map(([query]) => query)).toEqual([
      expect.objectContaining({ q: "an", cursor: undefined, limit: 100 }),
      expect.objectContaining({ q: "an", cursor: "k2", limit: 100 }),
    ]);
  });
});

const menuOf = async (name: string) => {
  fireEvent.click(await screen.findByRole("button", { name: `Aksi untuk ${name}` }));
  return screen.findByRole("menu");
};
const itemsOf = (menu: HTMLElement) =>
  within(menu)
    .getAllByRole("menuitem")
    .map((item) => item.textContent);

describe("Buka Kunci dan Buat Password Baru (AUTH-02, AUTH-10, Q-181, Q-182)", () => {
  const locked = student({
    id: "p2",
    user_id: "u2",
    username: "budi",
    name: "Budi",
    login_locked: true,
  });

  it("akun terkunci terlihat dan dapat disaring; yang lain tidak punya menu", async () => {
    open([student(), locked], "accounts:unlock");
    expect(
      within(await screen.findByRole("row", { name: /budi/ })).getByText("Terkunci"),
    ).toBeTruthy();
    expect(screen.getAllByText("Terkunci")).toHaveLength(1);
    expect(screen.queryByRole("button", { name: "Aksi untuk Ani (ani)" })).toBeNull();
    expect(itemsOf(await menuOf("Budi (budi)"))).toEqual(["Buka Kunci"]);

    fireEvent.click(screen.getByRole("checkbox", { name: "Hanya yang terkunci" }));
    await waitFor(() =>
      expect(api.listStudents).toHaveBeenLastCalledWith(
        expect.objectContaining({ login_locked: "true" }),
      ),
    );
  });

  it("Buka Kunci mengirim ID akun login, bukan ID siswa", async () => {
    open([locked], "accounts:unlock");
    accounts.unlockAccounts.mockResolvedValue({ processed: ["u2"], skipped: [] });
    fireEvent.click(within(await menuOf("Budi (budi)")).getByRole("menuitem"));
    const dialog = await screen.findByRole("alertdialog", { name: "Buka kunci Budi (budi)?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Buka Kunci" }));
    expect(await within(dialog).findByText("1 berhasil, 0 dilewati.")).toBeTruthy();
    expect(accounts.unlockAccounts).toHaveBeenCalledWith(["u2"]);
    await waitFor(() => expect(api.listStudents).toHaveBeenCalledTimes(2));
  });

  it("password baru: akibatnya dijelaskan, yang sedang ujian disebutkan", async () => {
    open([student(), locked], "credentials:reset");
    api.resetPasswords.mockResolvedValue({
      processed: ["p2"],
      skipped: [],
      sessions_kept: ["p2"],
    });
    const menu = await menuOf("Budi (budi)");
    expect(itemsOf(menu)).toEqual(["Buat Password Baru"]);
    fireEvent.click(within(menu).getByRole("menuitem"));
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText(/^Password lama langsung ditolak/)).toBeTruthy();
    expect(within(dialog).getByText(/belum bisa dilihat di aplikasi/)).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Buat Password Baru" }));
    expect(await within(dialog).findByText(/^Siswa berikut sedang mengerjakan ujian/)).toBeTruthy();
    expect(within(dialog).getByText("Budi (budi)")).toBeTruthy();
    expect(api.resetPasswords).toHaveBeenCalledWith(["p2"], expect.any(String));
  });

  it("massal: konfirmasi berjumlah, lalu lanjut dari potongan yang gagal dengan kunci sama", async () => {
    const many = Array.from({ length: 201 }, (_, n) =>
      student({ id: `s${n}`, user_id: `a${n}`, username: `siswa${n}`, name: `Siswa ${n}` }),
    );
    open(many, "credentials:reset");
    api.resetPasswords
      .mockImplementationOnce((ids: string[]) =>
        Promise.resolve({ processed: ids, skipped: [], sessions_kept: [] }),
      )
      .mockRejectedValueOnce(new Error("jaringan putus"))
      .mockResolvedValueOnce({
        processed: [],
        skipped: [{ id: "s200", reason: "forbidden" }],
        sessions_kept: [],
      });
    fireEvent.click(await screen.findByRole("button", { name: "Pilih Banyak" }));
    // Aksi ubah akun tidak ditawarkan tanpa `master:manage`.
    for (const name of ["Aktifkan", "Nonaktifkan", "Hapus", "Buka Kunci"]) {
      expect(screen.queryByRole("button", { name })).toBeNull();
    }
    fireEvent.click(screen.getByRole("checkbox", { name: "Pilih semua hasil (201)" }));
    fireEvent.click(screen.getByRole("button", { name: "Buat Password Baru" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Buat password baru untuk 201 siswa?",
    });
    const confirm = within(dialog).getByRole("button", { name: "Buat Password Baru" });
    expect(confirm).toHaveProperty("disabled", true);
    fireEvent.click(within(dialog).getByRole("checkbox", { name: /mengganti password 201 siswa/ }));
    fireEvent.click(confirm);

    expect(await within(dialog).findByText(/^Terhenti setelah 200 dari 201\./)).toBeTruthy();
    // Yang sudah selesai tidak terpilih lagi.
    expect(screen.getByText("1 terpilih")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Coba lagi" }));
    expect(await within(dialog).findByText("200 berhasil, 1 dilewati.")).toBeTruthy();
    expect(within(dialog).getByText("Anda tidak berwenang atas akun ini.")).toBeTruthy();
    const calls = api.resetPasswords.mock.calls as [string[], string][];
    expect(calls.map(([ids]) => ids.length)).toEqual([200, 1, 1]);
    expect(calls[2]).toEqual(calls[1]);
    expect(calls[1]?.[1]).not.toBe(calls[0]?.[1]);
  }, 20_000);
});
