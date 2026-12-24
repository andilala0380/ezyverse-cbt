import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";

import { AssignDialog } from "./AssignDialog";

const api = vi.hoisted(() => ({
  createAssignment: vi.fn(),
  listScopeExams: vi.fn(),
  listScopeClasses: vi.fn(),
  listScopeSubjects: vi.fn(),
  listScopeRooms: vi.fn(),
}));
vi.mock("../api", () => api);
// Pemilih pengguna diganti input polos: yang diuji di sini cakupan, bukan daftar pengguna.
vi.mock("./pickers", () => ({
  UserPicker: ({ id, onChange }: { id: string; onChange: (v: string | null) => void }) => (
    <input id={id} onChange={(event) => onChange(event.target.value || null)} />
  ),
}));
// Select Base UI diganti `<select>` bawaan agar pilihan dapat dipilih di jsdom.
vi.mock("@/shared/ui/option-select", () => ({
  OptionSelect: ({
    id,
    options,
    value,
    onChange,
    disabled,
  }: {
    id: string;
    options: { value: string; label: string }[];
    value: string | null;
    onChange: (value: string | null) => void;
    disabled?: boolean;
  }) => (
    <select
      id={id}
      value={value ?? ""}
      disabled={disabled}
      onChange={(event) => onChange(event.target.value || null)}
    >
      <option value="" />
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  ),
}));

const ROLES = [
  {
    id: "role-pengawas",
    key: "pengawas",
    name: "Pengawas",
    is_system: true,
    is_locked: false,
    permission_keys: [],
    parents: [],
    children: [],
    descendant_count: 0,
    holder_count: 0,
  },
] as unknown as Parameters<typeof AssignDialog>[0]["roles"];

const EXAMS = [
  {
    id: "e1",
    title: "PAS Matematika",
    session_windows: [
      { session_slot_id: "slot1", session_slot_name: "Sesi 1" },
      { session_slot_id: "slot2", session_slot_name: "Sesi 2" },
    ],
  },
  {
    id: "e2",
    title: "PAS Fisika",
    session_windows: [{ session_slot_id: "slot9", session_slot_name: "Sesi Pagi" }],
  },
];

function setup(...permissions: string[]) {
  act(() => useSession.getState().setPermissions(permissions));
  api.listScopeExams.mockResolvedValue(EXAMS);
  api.listScopeRooms.mockResolvedValue([
    { id: "r1", name: "Ruang 1" },
    { id: "r3", name: "Ruang 3" },
  ]);
  api.listScopeClasses.mockResolvedValue([{ id: "c1", class_code: "X-1" }]);
  api.listScopeSubjects.mockResolvedValue([{ id: "s1", code: "MTK", name: "Matematika" }]);
  api.createAssignment.mockResolvedValue({});
  const onClose = vi.fn();
  renderWithProviders(<AssignDialog roles={ROLES} onClose={onClose} />);
  return { onClose };
}

const select = (label: string) => screen.getByLabelText(label) as HTMLSelectElement;
const change = (label: string, value: string) =>
  fireEvent.change(select(label), { target: { value } });

/** Daftar combobox dibuka lewat tombolnya; di jsdom mengetik saja tidak membukanya. */
async function choose(label: string, option: string) {
  const input = screen.getByRole("combobox", { name: label });
  fireEvent.change(input, { target: { value: option.slice(0, 3) } });
  const field = input.parentElement as HTMLElement;
  fireEvent.click(within(field).getByRole("button", { name: "Tampilkan pilihan" }));
  fireEvent.click(await screen.findByRole("option", { name: option }));
}

function fillUserAndRole() {
  fireEvent.change(screen.getByLabelText("Pengguna"), { target: { value: "u1" } });
  change("Peran", "role-pengawas");
}

const submit = () => fireEvent.click(screen.getByRole("button", { name: "Tugaskan" }));

beforeEach(() => {
  act(() => useSession.getState().clear());
});
afterEach(() => vi.clearAllMocks());

describe("AssignDialog cakupan (PRD 3.3, Q-140)", () => {
  it("cakupan ruang ujian: mengirim ujian dan ruang terpilih", async () => {
    const { onClose } = setup("access:manage", "exams:view", "master:view");
    fillUserAndRole();
    change("Cakupan", "exam_room");
    await waitFor(() => expect(api.listScopeRooms).toHaveBeenCalled());
    await choose("Ujian", "PAS Matematika");
    await choose("Ruang", "Ruang 3");
    submit();

    await waitFor(() => expect(api.createAssignment).toHaveBeenCalledTimes(1));
    expect(api.createAssignment.mock.calls[0]?.[0]).toEqual({
      user_id: "u1",
      role_id: "role-pengawas",
      scope: { type: "exam_room", exam_id: "e1", room_id: "r3" },
      valid_from: null,
      valid_until: null,
    });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("sesi diambil dari jadwal ujian terpilih dan dikosongkan saat ujian diganti", async () => {
    setup("access:manage", "exams:view", "master:view");
    fillUserAndRole();
    change("Cakupan", "exam_session");
    expect(select("Sesi").disabled).toBe(true);
    expect(screen.getByText(/Pilih ujian lebih dulu/)).toBeTruthy();

    await choose("Ujian", "PAS Matematika");
    const sessions = () => [...select("Sesi").options].map((option) => option.text).slice(1);
    await waitFor(() => expect(sessions()).toEqual(["Sesi 1", "Sesi 2"]));
    change("Sesi", "slot2");
    expect(select("Sesi").value).toBe("slot2");

    await choose("Ujian", "PAS Fisika");
    await waitFor(() => expect(sessions()).toEqual(["Sesi Pagi"]));
    expect(select("Sesi").value).toBe("");

    // Rujukan wajib diperiksa di browser sebelum dikirim.
    submit();
    expect(await screen.findByText("Wajib diisi.")).toBeTruthy();
    expect(api.createAssignment).not.toHaveBeenCalled();
  });

  it("rujukan tidak ada (404) dan ruang tidak dipakai ujian tampil di field-nya", async () => {
    setup("access:manage", "exams:view", "master:view");
    fillUserAndRole();
    change("Cakupan", "class");
    await choose("Kelas", "X-1");
    api.createAssignment.mockRejectedValueOnce(
      new ApiError(404, {
        code: "not_found",
        message: "Tidak ditemukan.",
        details: { entity: "class" },
      }),
    );
    submit();
    expect(await screen.findByText("Tidak ditemukan atau sudah dihapus.")).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "Kelas" }).getAttribute("aria-invalid")).toBe(
      "true",
    );

    change("Cakupan", "exam_room");
    await choose("Ujian", "PAS Matematika");
    await choose("Ruang", "Ruang 1");
    api.createAssignment.mockRejectedValueOnce(
      new ApiError(422, {
        code: "constraint_violation",
        message: "Prasyarat cakupan tidak terpenuhi.",
        details: { constraint: "prerequisite_scope" },
      }),
    );
    submit();
    expect(await screen.findByText("Tidak dipakai ujian ini.")).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "Ruang" }).getAttribute("aria-invalid")).toBe(
      "true",
    );
  });

  it("galat 422 rujukan cakupan (`scope.<kolom>`) dipetakan ke field", async () => {
    setup("access:manage", "exams:view", "master:view");
    fillUserAndRole();
    change("Cakupan", "subject");
    await choose("Mata pelajaran", "MTK — Matematika");
    api.createAssignment.mockRejectedValueOnce(
      new ApiError(422, {
        code: "validation_failed",
        message: "Isian tidak valid.",
        details: { fields: [{ field: "scope.subject_id", code: "invalid" }] },
      }),
    );
    submit();
    await waitFor(() =>
      expect(
        screen.getByRole("combobox", { name: "Mata pelajaran" }).getAttribute("aria-invalid"),
      ).toBe("true"),
    );
  });

  it("tanpa izin lihat ujian, cakupan ujian tidak dapat dipilih", () => {
    setup("access:manage", "master:view");
    const types = [...select("Cakupan").options].map((option) => option.value).slice(1);
    expect(types).toEqual(["tenant", "class", "subject"]);
    expect(screen.getByText(/Cakupan ujian butuh izin melihat ujian/)).toBeTruthy();
    expect(api.listScopeExams).not.toHaveBeenCalled();
  });
});
