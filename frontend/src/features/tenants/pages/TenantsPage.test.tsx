import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "../../../test/render";
import type { Tenant } from "../api";
import { NEXT_STATUSES } from "../schema";

import TenantsPage from "./TenantsPage";

const { listTenants, listPlans } = vi.hoisted(() => ({
  listTenants: vi.fn(),
  listPlans: vi.fn(),
}));
vi.mock("../api", () => ({
  listTenants,
  listPlans,
  createTenant: vi.fn(),
  updateTenant: vi.fn(),
  impersonate: vi.fn(),
}));

function tenant(over: Partial<Tenant>): Tenant {
  return {
    id: "t1",
    name: "SMA Contoh",
    slug: "sma-contoh",
    npsn: "10000001",
    education_level: "sma",
    timezone: "Asia/Jakarta",
    plan_id: "p1",
    status: "active",
    created_at: "2026-12-01T00:00:00Z",
    default_host: "sma-contoh.goschool.id",
    ...over,
  };
}

afterEach(() => vi.clearAllMocks());

describe("transisi status tenant (Q-104)", () => {
  it("terminated tidak bisa berpindah; trial bisa ke semua status lain", () => {
    expect(NEXT_STATUSES.terminated).toEqual([]);
    expect(NEXT_STATUSES.trial).toEqual(["active", "suspended", "terminated"]);
    expect(NEXT_STATUSES.active).not.toContain("trial");
  });
});

describe("TenantsPage (PLT-01, PLT-04)", () => {
  it("menampilkan tenant dengan nama paket dan status", async () => {
    listPlans.mockResolvedValue([{ id: "p1", name: "Basic" }]);
    listTenants.mockResolvedValue({ items: [tenant({})], next_cursor: null });
    renderWithProviders(<TenantsPage />);
    const row = (await screen.findByText("SMA Contoh")).closest("tr");
    expect(row).toBeTruthy();
    const cells = within(row as HTMLElement);
    expect(await cells.findByText("Basic")).toBeTruthy();
    expect(cells.getByText("Aktif")).toBeTruthy();
    expect(listTenants).toHaveBeenCalledWith({ status: undefined, cursor: undefined, limit: 50 });
  });

  it("aksi baris hanya menawarkan transisi status yang sah", async () => {
    listPlans.mockResolvedValue([]);
    listTenants.mockResolvedValue({ items: [tenant({ status: "suspended" })], next_cursor: null });
    renderWithProviders(<TenantsPage />);
    fireEvent.click(await screen.findByRole("button", { name: "Aksi untuk SMA Contoh" }));
    const menu = await screen.findByRole("menu");
    const items = within(menu)
      .getAllByRole("menuitem")
      .map((item) => item.textContent);
    expect(items).toEqual(["Ubah profil", "Impersonasi", "Aktifkan", "Akhiri"]);
  });

  it("403 dari server ditampilkan sebagai pesan galat", async () => {
    const { ApiError } = await import("@/shared/lib/api-client");
    listPlans.mockResolvedValue([]);
    listTenants.mockRejectedValue(
      new ApiError(403, { code: "forbidden", message: "Anda tidak memiliki izin.", details: {} }),
    );
    renderWithProviders(<TenantsPage />);
    expect((await screen.findByRole("alert")).textContent).toBe("Anda tidak memiliki izin.");
  });
});
