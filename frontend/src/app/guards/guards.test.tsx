import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { act } from "react";
import { I18nextProvider } from "react-i18next";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { useSession } from "@/shared/lib/session";

import { RequireArea } from "./RequireArea";
import { RequireAuth } from "./RequireAuth";
import { RequirePermission } from "./RequirePermission";

const refreshSession = vi.hoisted(() => vi.fn<() => Promise<boolean>>());
vi.mock("@/shared/lib/api-client", () => ({ refreshSession }));

function renderAt(path: string) {
  const router = createMemoryRouter(
    [
      { path: "/login", element: <p>halaman login</p> },
      {
        element: <RequireAuth />,
        children: [
          {
            element: <RequireArea area="exam" />,
            children: [{ path: "/exam", element: <p>area ujian</p> }],
          },
          {
            element: <RequireArea area="admin" />,
            children: [
              { path: "/admin", element: <p>area staf</p> },
              {
                element: <RequirePermission perm="students:view" />,
                children: [{ path: "/admin/students", element: <p>daftar siswa</p> }],
              },
            ],
          },
        ],
      },
    ],
    { initialEntries: [path] },
  );
  render(
    <I18nextProvider i18n={i18n}>
      <RouterProvider router={router} />
    </I18nextProvider>,
  );
  return router;
}

function signIn(role: string) {
  act(() =>
    useSession.getState().setTokens({
      access_token: "token",
      token_type: "Bearer",
      expires_in: 900,
      user: { id: "u1", username: "pengguna", role },
      role_switch_required: false,
    }),
  );
}

afterEach(() => {
  // Lepas router dulu agar guard tidak bereaksi pada sesi yang dikosongkan.
  cleanup();
  act(() => useSession.getState().clear());
  refreshSession.mockReset();
});

describe("guard", () => {
  it("tanpa sesi: refresh dicoba sekali, gagal → /login", async () => {
    refreshSession.mockResolvedValue(false);
    const router = renderAt("/admin");
    await screen.findByText("halaman login");
    expect(refreshSession).toHaveBeenCalledTimes(1);
    expect(router.state.location.pathname).toBe("/login");
  });

  it("refresh berhasil memulihkan sesi tanpa ke /login", async () => {
    refreshSession.mockImplementation(async () => {
      useSession.getState().setTokens({
        access_token: "token",
        token_type: "Bearer",
        expires_in: 900,
        user: { id: "u1", username: "pengguna", role: "guru" },
        role_switch_required: false,
      });
      return true;
    });
    renderAt("/admin");
    await screen.findByText("area staf");
  });

  it("siswa di /admin dialihkan ke /exam", async () => {
    signIn("siswa");
    const router = renderAt("/admin");
    await screen.findByText("area ujian");
    expect(router.state.location.pathname).toBe("/exam");
  });

  it("staf di /exam dialihkan ke /admin", async () => {
    signIn("proktor");
    const router = renderAt("/exam");
    await screen.findByText("area staf");
    expect(router.state.location.pathname).toBe("/admin");
  });

  it("RequirePermission menampilkan halaman terlarang tanpa izin", async () => {
    signIn("guru");
    renderAt("/admin/students");
    await screen.findByText(i18n.t("common.pages.forbidden"));
    act(() => useSession.getState().setPermissions(["students:view"]));
    await waitFor(() => expect(screen.getByText("daftar siswa")).toBeDefined());
  });
});
