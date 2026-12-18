import { fireEvent, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "../../../test/render";

import { SimulationTab } from "./SimulationTab";

const { simulate } = vi.hoisted(() => ({ simulate: vi.fn() }));
vi.mock("../api", () => ({ simulate }));
// Pemilih diganti input polos: yang diuji di sini alur Simulasi, bukan pemilihnya.
vi.mock("./pickers", () => ({
  UserPicker: ({ id, onChange }: { id: string; onChange: (v: string | null) => void }) => (
    <input id={id} onChange={(event) => onChange(event.target.value || null)} />
  ),
  PermissionPicker: ({ id, onChange }: { id: string; onChange: (v: string | null) => void }) => (
    <input id={id} onChange={(event) => onChange(event.target.value || null)} />
  ),
}));

afterEach(() => vi.clearAllMocks());

describe("SimulationTab (PRD 3.7, Q-082)", () => {
  it("isian belum lengkap tidak dikirim", () => {
    renderWithProviders(<SimulationTab />);
    fireEvent.click(screen.getByRole("button", { name: "Jalankan simulasi" }));
    expect(screen.getByRole("alert").textContent).toBe("Lengkapi pengguna, izin, dan sumber daya.");
    expect(simulate).not.toHaveBeenCalled();
  });

  it("hasil keputusan, alasan, dan kebijakan penentu ditampilkan", async () => {
    simulate.mockResolvedValue({
      decision: "deny",
      reason: "policy_forbid",
      rbac_granted: true,
      policy_ids: ["jam-kerja"],
    });
    renderWithProviders(<SimulationTab />);
    fireEvent.change(screen.getByLabelText("Pengguna"), { target: { value: "u1" } });
    fireEvent.change(screen.getByLabelText("Izin"), { target: { value: "students:view" } });
    fireEvent.click(screen.getByRole("button", { name: "Jalankan simulasi" }));
    const result = await screen.findByRole("status");
    expect(simulate).toHaveBeenCalledWith({
      user_id: "u1",
      permission: "students:view",
      resource: { type: "tenant" },
    });
    expect(result.textContent).toContain("Ditolak");
    expect(result.textContent).toContain("Menurut peran: izin dimiliki.");
    expect(result.textContent).toContain("Kebijakan penentu: jam-kerja");
  });
});
