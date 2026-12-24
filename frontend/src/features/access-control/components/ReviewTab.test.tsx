import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";

import { ReviewTab } from "./ReviewTab";

const { reviewPermission, reviewUser } = vi.hoisted(() => ({
  reviewPermission: vi.fn(),
  reviewUser: vi.fn(),
}));
vi.mock("../api", () => ({
  reviewPermission,
  reviewUser,
  listPermissions: vi.fn(),
  listAssignments: vi.fn(),
  // Daftar rujukan label cakupan (Q-140); tanpa izin lihat tidak dimuat.
  listScopeExams: vi.fn(),
  listScopeClasses: vi.fn(),
  listScopeSubjects: vi.fn(),
  listScopeRooms: vi.fn(),
}));

const STAF = { id: "u-staf", username: "staf1" };
const ROLE = { id: "r-staf", key: "staf_tu", name: "Staf TU" };
const PARENT = { id: "r-base", key: "staf_dasar", name: "Staf Dasar" };
const SCOPE = { type: "tenant" };

afterEach(() => {
  vi.clearAllMocks();
  act(() => useSession.getState().clear());
});

describe("ReviewTab (PRD 3.7)", () => {
  it("Siapa bisa X lalu klik pemegang membuka Y bisa apa", async () => {
    act(() => useSession.getState().setPermissions(["access:review"]));
    reviewPermission.mockResolvedValue({
      permission: { key: "master:view", sensitivity: "low" },
      policies: [],
      items: [
        {
          user: STAF,
          assigned_role: ROLE,
          source_role: PARENT,
          path: ["staf_tu", "staf_dasar"],
          scope: SCOPE,
          valid_from: "2026-01-01T00:00:00Z",
          valid_until: null,
        },
      ],
      next_cursor: null,
    });
    reviewUser.mockResolvedValue({
      user: { ...STAF, role: "staff", status: "active" },
      assignments: [
        {
          id: "a1",
          role: ROLE,
          scope: SCOPE,
          valid_from: "2026-01-01T00:00:00Z",
          valid_until: null,
          permissions: [
            { key: "students:view", path: ["staf_tu"], source_role: ROLE },
            { key: "master:view", path: ["staf_tu", "staf_dasar"], source_role: PARENT },
          ],
        },
      ],
    });
    renderWithProviders(<ReviewTab />);

    fireEvent.change(screen.getByLabelText("Izin"), { target: { value: "master:view" } });
    const holder = await screen.findByRole("button", { name: "Lihat akses staf1" });
    expect(reviewPermission).toHaveBeenCalledWith("master:view", { cursor: undefined, limit: 50 });
    expect(screen.getByText("staf_tu → staf_dasar")).toBeTruthy();

    fireEvent.click(holder);
    const whatCan = screen.getByRole("region", { name: "Y bisa apa" });
    expect(await within(whatCan).findByText("students:view")).toBeTruthy();
    expect(reviewUser).toHaveBeenCalledWith("u-staf");
    expect(within(whatCan).getByText("(dari Staf Dasar)", { exact: false })).toBeTruthy();
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("heading", { name: "Y bisa apa" })),
    );
  });
});
