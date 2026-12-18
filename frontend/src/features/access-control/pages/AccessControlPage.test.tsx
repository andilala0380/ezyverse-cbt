import { screen } from "@testing-library/react";
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";

import AccessControlPage from "./AccessControlPage";

vi.mock("../components/RolesTab", () => ({ RolesTab: () => "panel-roles" }));
vi.mock("../components/AssignmentsTab", () => ({ AssignmentsTab: () => "panel-assignments" }));
vi.mock("../components/ConstraintsTab", () => ({ ConstraintsTab: () => "panel-constraints" }));
vi.mock("../components/PoliciesTab", () => ({ PoliciesTab: () => "panel-policies" }));
vi.mock("../components/ReviewTab", () => ({ ReviewTab: () => "panel-review" }));
vi.mock("../components/SimulationTab", () => ({ SimulationTab: () => "panel-simulation" }));

afterEach(() => act(() => useSession.getState().clear()));

const tabNames = () => screen.getAllByRole("tab").map((tab) => tab.textContent);

describe("AccessControlPage (FE §9, PRD 3.7)", () => {
  it("access:manage melihat semua tab; tab pertama aktif", () => {
    act(() => useSession.getState().setPermissions(["access:manage"]));
    renderWithProviders(<AccessControlPage />);
    expect(tabNames()).toEqual([
      "Peran",
      "Penugasan",
      "Batasan",
      "Kebijakan",
      "Tinjauan Akses",
      "Simulasi",
    ]);
    expect(screen.getByText("panel-roles")).toBeTruthy();
  });

  it("access:review hanya melihat Tinjauan Akses dan Simulasi", () => {
    act(() => useSession.getState().setPermissions(["access:review"]));
    renderWithProviders(<AccessControlPage />);
    expect(tabNames()).toEqual(["Tinjauan Akses", "Simulasi"]);
    expect(screen.getByText("panel-review")).toBeTruthy();
  });

  it("tab dari URL dipakai bila diizinkan, diabaikan bila tidak", () => {
    act(() => useSession.getState().setPermissions(["access:review"]));
    const first = renderWithProviders(<AccessControlPage />, {
      route: "/admin/access-control?tab=simulation",
    });
    expect(screen.getByText("panel-simulation")).toBeTruthy();
    first.unmount();
    renderWithProviders(<AccessControlPage />, { route: "/admin/access-control?tab=roles" });
    expect(screen.queryByText("panel-roles")).toBe(null);
    expect(screen.getByText("panel-review")).toBeTruthy();
  });
});
