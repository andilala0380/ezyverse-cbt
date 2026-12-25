import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";

import { UserPicker } from "./pickers";

const api = vi.hoisted(() => ({ listAssignments: vi.fn(), listStaff: vi.fn() }));
vi.mock("../api", () => api);

const NEW_STAFF = "Budi Santoso (budi)";

beforeEach(() => {
  act(() => useSession.getState().clear());
  api.listAssignments.mockResolvedValue({
    items: [
      { user: { id: "u1", username: "admin" } },
      { user: { id: "u1", username: "admin" } },
      { user: { id: "s1", username: "siswa-1" } },
    ],
    next_cursor: null,
  });
  api.listStaff.mockResolvedValue([
    { id: "u1", username: "admin", name: null },
    { id: "u2", username: "budi", name: "Budi Santoso" },
  ]);
});
afterEach(() => vi.clearAllMocks());

async function options(permissions: string[]) {
  act(() => useSession.getState().setPermissions(permissions));
  const onChange = vi.fn();
  renderWithProviders(<UserPicker id="pengguna" value={null} onChange={onChange} />);
  fireEvent.click(await screen.findByRole("button", { name: "Tampilkan pilihan" }));
  await waitFor(() => expect(screen.getAllByRole("option").length).toBeGreaterThan(0));
  return { onChange, labels: screen.getAllByRole("option").map((item) => item.textContent) };
}

describe("UserPicker (Q-108)", () => {
  it("menggabungkan penugasan dan daftar staf sehingga akun tanpa penugasan bisa dipilih", async () => {
    const { onChange, labels } = await options(["access:manage", "users:view"]);
    expect(labels).toEqual(["admin", NEW_STAFF, "siswa-1"]);
    fireEvent.click(screen.getByRole("option", { name: NEW_STAFF }));
    expect(onChange).toHaveBeenCalledWith("u2");
  });

  it("tanpa users:view hanya memakai data penugasan", async () => {
    const { labels } = await options(["access:manage"]);
    expect(labels).toEqual(["admin", "siswa-1"]);
    expect(api.listStaff).not.toHaveBeenCalled();
  });

  it("tanpa access:manage memakai daftar staf saja", async () => {
    const { labels } = await options(["users:view"]);
    expect(labels).toEqual(["admin", NEW_STAFF]);
    expect(api.listAssignments).not.toHaveBeenCalled();
  });

  it("tanpa kedua izin tidak memuat apa pun", () => {
    renderWithProviders(<UserPicker id="pengguna" value={null} onChange={vi.fn()} />);
    expect(screen.getByText(/Daftar pengguna butuh izin/)).toBeTruthy();
    expect(api.listAssignments).not.toHaveBeenCalled();
    expect(api.listStaff).not.toHaveBeenCalled();
  });
});
