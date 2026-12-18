import { screen, waitFor } from "@testing-library/react";
import { act } from "react";
import { Route, Routes } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../test/render";

import ImpersonatePage from "./ImpersonatePage";

const { receiveImpersonation, GET } = vi.hoisted(() => ({
  receiveImpersonation: vi.fn(),
  GET: vi.fn(),
}));
vi.mock("@/shared/lib/impersonation", () => ({ receiveImpersonation }));
vi.mock("@/shared/lib/api-client", () => ({ api: { GET } }));

const HOME = "beranda-admin";
const TOKEN = { access_token: "tok-imp", ends_at: "2026-12-18T10:00:00Z" };

function renderPage(consoleHost: string | null) {
  renderWithProviders(
    <Routes>
      <Route path="/impersonate" element={<ImpersonatePage consoleHost={consoleHost} />} />
      <Route path="/admin" element={HOME} />
    </Routes>,
    { route: "/impersonate" },
  );
}

function deliver() {
  const onToken = receiveImpersonation.mock.calls[0]?.[1] as (t: typeof TOKEN) => void;
  act(() => onToken(TOKEN));
}

afterEach(() => {
  vi.clearAllMocks();
  Object.defineProperty(window, "opener", { value: null, configurable: true, writable: true });
  act(() => useSession.getState().clear());
});

describe("ImpersonatePage (PLT-04, Q-107 a)", () => {
  it("dibuka tanpa konsol: tidak menunggu token", () => {
    renderPage("admin.goschool.id");
    expect(screen.getByRole("status").textContent).toMatch(/Tidak ada sesi impersonasi/);
    expect(receiveImpersonation).not.toHaveBeenCalled();
  });

  it("token dari konsol: sesi impersonasi dimulai, pengguna dimuat, masuk ke /admin", async () => {
    Object.defineProperty(window, "opener", { value: {}, configurable: true, writable: true });
    receiveImpersonation.mockReturnValue(() => undefined);
    GET.mockResolvedValue({ data: { user: { id: "u1", username: "support" } } });
    renderPage("admin.goschool.id");
    expect(receiveImpersonation.mock.calls[0]?.[0]).toBe("admin.goschool.id");
    expect(screen.getByRole("status").textContent).toMatch(/Menunggu sesi/);

    deliver();
    expect(await screen.findByText("beranda-admin")).toBeTruthy();
    expect(GET).toHaveBeenCalledWith("/api/v1/auth/me");
    const session = useSession.getState();
    expect(session).toMatchObject({ accessToken: "tok-imp", impersonating: true });
    expect(session.user?.username).toBe("support");
  });

  it("gagal memuat pengguna: sesi dikosongkan dan pesan gagal tampil", async () => {
    Object.defineProperty(window, "opener", { value: {}, configurable: true, writable: true });
    receiveImpersonation.mockReturnValue(() => undefined);
    GET.mockRejectedValue(new Error("401"));
    renderPage("admin.goschool.id");
    deliver();
    await waitFor(() => expect(screen.getByRole("status").textContent).toMatch(/gagal dimulai/));
    expect(useSession.getState()).toMatchObject({ accessToken: null, impersonating: false });
  });
});
