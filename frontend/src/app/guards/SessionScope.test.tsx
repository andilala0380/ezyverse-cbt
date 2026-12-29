import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError } from "@/shared/lib/api-client";
import type { ServerEvent } from "@/shared/lib/realtime";
import { useSession } from "@/shared/lib/session";
import { onSessionEnding } from "@/shared/lib/session-ending";

import { RequirePermission } from "./RequirePermission";
import { SessionScope } from "./SessionScope";

const get = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/api-client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/shared/lib/api-client")>()),
  api: { GET: get },
}));

const realtime = vi.hoisted(() => ({
  handler: null as ((event: ServerEvent) => void) | null,
  active: false,
}));
vi.mock("@/shared/lib/realtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/shared/lib/realtime")>()),
  useRealtime: (onEvent: (event: ServerEvent) => void, active: boolean) => {
    realtime.handler = onEvent;
    realtime.active = active;
    return null;
  },
}));

const screenLib = vi.hoisted(() => ({
  exitFullscreen: vi.fn(() => Promise.resolve()),
  releaseWakeLock: vi.fn(() => Promise.resolve()),
}));
vi.mock("@/shared/lib/screen", () => screenLib);

const SID = "0193a000-0000-7000-8000-00000000c001";

function me(permissions: string[]) {
  return {
    data: {
      user: { id: "u1", username: "guru1", role: "guru" },
      roles: [{ id: "r1", key: "peran_a", name: "Peran A", active: true }],
      role_switch_required: false,
      permissions: permissions.map((key) => ({ key, scopes: [] })),
    },
  };
}

function renderScope() {
  const router = createMemoryRouter(
    [
      { path: "/login", element: <p>halaman login</p> },
      {
        element: <SessionScope />,
        children: [
          {
            element: <RequirePermission perm="students:view" />,
            children: [{ path: "/admin/students", element: <p>daftar siswa</p> }],
          },
        ],
      },
    ],
    { initialEntries: ["/admin/students"] },
  );
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <RouterProvider router={router} />
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return { router, client };
}

function emit(event: ServerEvent) {
  act(() => realtime.handler?.(event));
}

beforeEach(() => {
  get.mockReset();
  screenLib.exitFullscreen.mockClear();
  screenLib.releaseWakeLock.mockClear();
  useSession.setState({ accessToken: "token", sessionId: SID, user: me([]).data.user });
});
afterEach(() => {
  act(() => useSession.getState().clear());
});

describe("SessionScope (FE §8, §9)", () => {
  it("halaman tampil setelah me dimuat; izin efektif masuk store", async () => {
    get.mockResolvedValue(me(["students:view"]));
    renderScope();
    expect(screen.getByRole("status")).toBeDefined();
    await screen.findByText("daftar siswa");
    expect(get).toHaveBeenCalledWith("/api/v1/auth/me");
    expect(useSession.getState().permissions?.has("students:view")).toBe(true);
    expect(realtime.active).toBe(true);
  });

  it("me ditolak 401 → sesi dikosongkan", async () => {
    get.mockRejectedValue(
      new ApiError(401, { code: "session_revoked", message: "Sesi berakhir.", details: {} }),
    );
    renderScope();
    await waitFor(() => expect(useSession.getState().accessToken).toBeNull());
  });

  it("me gagal karena server → halaman gagal dimuat dengan Coba lagi", async () => {
    get.mockRejectedValueOnce(
      new ApiError(500, { code: "internal_error", message: "Galat.", details: {} }),
    );
    get.mockResolvedValueOnce(me(["students:view"]));
    renderScope();
    fireEvent.click(await screen.findByRole("button", { name: i18n.t("common.actions.retry") }));
    await screen.findByText("daftar siswa");
  });

  it("force_logout sesi ini: layar penuh dan wake lock dilepas, dialog, lalu /login", async () => {
    get.mockResolvedValue(me(["students:view"]));
    const { router, client } = renderScope();
    await screen.findByText("daftar siswa");
    emit({ type: "force_logout", data: { session_id: SID } });

    const dialog = await screen.findByRole("alertdialog");
    expect(dialog.textContent).toContain(i18n.t("auth.ended.force_logout"));
    expect(screen.queryByText("daftar siswa")).toBeNull();
    expect(screenLib.exitFullscreen).toHaveBeenCalledTimes(1);
    expect(screenLib.releaseWakeLock).toHaveBeenCalledTimes(1);
    expect(realtime.active).toBe(false);

    fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.ended.confirm") }));
    await screen.findByText("halaman login");
    expect(router.state.location.pathname).toBe("/login");
    await waitFor(() => expect(useSession.getState().accessToken).toBeNull());
    expect(client.getQueryCache().getAll()).toHaveLength(0);
  });

  it("jawaban yang tertunda dikirim sebelum dialog; event berulang diabaikan", async () => {
    get.mockResolvedValue(me(["students:view"]));
    renderScope();
    await screen.findByText("daftar siswa");
    let sent: () => void = () => undefined;
    const task = vi.fn(() => new Promise<void>((resolve) => (sent = resolve)));
    const release = onSessionEnding(task);
    emit({ type: "kick", data: {} });
    emit({ type: "force_logout", data: { session_id: SID } });
    expect(screen.getByText("daftar siswa")).toBeDefined();
    sent();
    expect((await screen.findByRole("alertdialog")).textContent).toContain(
      i18n.t("auth.ended.kick"),
    );
    expect(task).toHaveBeenCalledTimes(1);
    release();
  });

  it("force_logout sesi lain diabaikan", async () => {
    get.mockResolvedValue(me(["students:view"]));
    renderScope();
    await screen.findByText("daftar siswa");
    emit({ type: "force_logout", data: { session_id: "sesi-lain" } });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByText("daftar siswa")).toBeDefined();
  });

  it("kick memakai alur yang sama dengan pesan sendiri", async () => {
    get.mockResolvedValue(me(["students:view"]));
    renderScope();
    await screen.findByText("daftar siswa");
    emit({ type: "kick", data: {} });
    expect((await screen.findByRole("alertdialog")).textContent).toContain(
      i18n.t("auth.ended.kick"),
    );
  });

  it("authz_changed memuat ulang me dan menerapkan izin baru", async () => {
    get.mockResolvedValueOnce(me(["students:view"]));
    get.mockResolvedValueOnce(me([]));
    renderScope();
    await screen.findByText("daftar siswa");
    emit({ type: "authz_changed", data: {} });
    await screen.findByText(i18n.t("common.pages.forbidden"));
    expect(get).toHaveBeenCalledTimes(2);
  });
});
