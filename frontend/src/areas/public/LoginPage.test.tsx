import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError, type ErrorCode } from "@/shared/lib/api-client";
import { DEVICE_ID_KEY } from "@/shared/lib/device";
import { useSession } from "@/shared/lib/session";

import LoginPage from "./LoginPage";
import { REMEMBER_KEY, RETRY_MS } from "./login/use-login";

const post = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/api-client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/shared/lib/api-client")>()),
  api: { POST: post },
}));

const TOKENS = {
  access_token: "token",
  token_type: "Bearer",
  expires_in: 900,
  user: { id: "u1", username: "siswa1", role: "siswa" },
  role_switch_required: false,
};

const fail = (code: ErrorCode, message: string, details: Record<string, unknown> = {}) =>
  Promise.reject(new ApiError(403, { code, message, details }));
const ok = () => Promise.resolve({ data: TOKENS });

type Body = { username: string; request_reset: boolean; auto_retry: boolean; device_id: string };
const bodies = () => post.mock.calls.map((call) => (call[1] as { body: Body }).body);

function renderLogin(state?: unknown) {
  const router = createMemoryRouter(
    [
      { path: "/login", element: <LoginPage /> },
      { path: "/", element: <p data-testid="beranda" /> },
      { path: "/admin/ujian", element: <p data-testid="halaman-asal" /> },
    ],
    { initialEntries: [{ pathname: "/login", state }] },
  );
  render(
    <I18nextProvider i18n={i18n}>
      <RouterProvider router={router} />
    </I18nextProvider>,
  );
  return router;
}

function fillAndSubmit(username = "siswa1", password = "rahasia-uji") {
  fireEvent.change(screen.getByLabelText(i18n.t("auth.login.username")), {
    target: { value: username },
  });
  fireEvent.change(screen.getByLabelText(i18n.t("auth.login.password")), {
    target: { value: password },
  });
  fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.login.submit") }));
}

beforeEach(() => {
  post.mockReset();
});
afterEach(() => {
  vi.useRealTimers();
  act(() => useSession.getState().clear());
});

describe("LoginPage (FE §8)", () => {
  it("login berhasil mengirim identitas perangkat lalu ke beranda", async () => {
    post.mockImplementation(ok);
    const router = renderLogin();
    fillAndSubmit();
    await screen.findByTestId("beranda");
    expect(router.state.location.pathname).toBe("/");
    expect(useSession.getState().accessToken).toBe("token");
    const [body] = bodies();
    expect(body).toMatchObject({ username: "siswa1", request_reset: false, auto_retry: false });
    expect(body?.device_id).toBe(localStorage.getItem(DEVICE_ID_KEY));
    expect(post.mock.calls[0]?.[1]).toMatchObject({ body: { device_label: expect.any(String) } });
  });

  it("kembali ke halaman asal yang disimpan RequireAuth", async () => {
    post.mockImplementation(ok);
    renderLogin({ from: "/admin/ujian" });
    fillAndSubmit();
    await screen.findByTestId("halaman-asal");
  });

  it("Ingat saya hanya menyimpan username", async () => {
    post.mockImplementation(ok);
    renderLogin();
    fireEvent.click(screen.getByRole("checkbox", { name: i18n.t("auth.login.remember") }));
    fillAndSubmit("siswa1", "rahasia-uji");
    await screen.findByTestId("beranda");
    expect(localStorage.getItem(REMEMBER_KEY)).toBe("siswa1");
    expect(JSON.stringify({ ...localStorage })).not.toContain("rahasia-uji");
  });

  it("username yang diingat terisi; tanpa centang dihapus", async () => {
    localStorage.setItem(REMEMBER_KEY, "siswa1");
    post.mockImplementation(ok);
    renderLogin();
    expect(screen.getByLabelText(i18n.t("auth.login.username"))).toHaveProperty("value", "siswa1");
    fireEvent.click(screen.getByRole("checkbox", { name: i18n.t("auth.login.remember") }));
    fillAndSubmit();
    await screen.findByTestId("beranda");
    expect(localStorage.getItem(REMEMBER_KEY)).toBeNull();
  });

  it("invalid_credentials menampilkan pesan server", async () => {
    post.mockImplementation(() => fail("invalid_credentials", "Username atau password salah."));
    renderLogin();
    fillAndSubmit();
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Username atau password salah.",
    );
  });

  it("account_in_use → ResetLoginModal → request_reset", async () => {
    post.mockImplementationOnce(() => fail("account_in_use", "Akun ini sedang aktif."));
    post.mockImplementationOnce(() =>
      fail("login_reset_pending", "Permintaan reset login menunggu persetujuan."),
    );
    renderLogin();
    fillAndSubmit();
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain(i18n.t("auth.reset.title"));
    expect(dialog.textContent).toContain("Akun ini sedang aktif.");
    fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.reset.request") }));
    await screen.findByText(i18n.t("auth.waiting.title"));
    expect(bodies()[1]).toMatchObject({ request_reset: true, auto_retry: false });
  });

  it("ResetLoginModal dapat dibatalkan", async () => {
    post.mockImplementation(() => fail("account_in_use", "Akun ini sedang aktif."));
    renderLogin();
    fillAndSubmit();
    await screen.findByRole("dialog");
    fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.reset.cancel") }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("device_approval_pending: coba ulang 5 detik dengan auto_retry, Esc tidak menutup", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    post.mockImplementationOnce(() => fail("device_approval_pending", "Menunggu izin pengawas."));
    post.mockImplementationOnce(() => fail("device_approval_pending", "Menunggu izin pengawas."));
    post.mockImplementationOnce(ok);
    const router = renderLogin();
    fillAndSubmit();
    await screen.findByText(i18n.t("auth.waiting.title"));
    expect(screen.getByRole("timer").textContent).toBe("00:00");

    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RETRY_MS - 100);
    });
    expect(screen.getByRole("dialog")).toBeDefined();
    expect(post).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
    expect(post).toHaveBeenCalledTimes(2);
    expect(bodies()[1]).toMatchObject({ auto_retry: true, request_reset: false });

    await act(async () => {
      await vi.advanceTimersByTimeAsync(RETRY_MS);
    });
    await screen.findByTestId("beranda");
    expect(router.state.location.pathname).toBe("/");
    expect(post).toHaveBeenCalledTimes(3);
  });

  it("Batalkan menghentikan coba ulang", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    post.mockImplementation(() => fail("login_reset_pending", "Menunggu persetujuan."));
    renderLogin();
    fillAndSubmit();
    await screen.findByText(i18n.t("auth.waiting.title"));
    fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.waiting.cancel") }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RETRY_MS * 3);
    });
    expect(post).toHaveBeenCalledTimes(1);
  });

  it("device_request_rejected menutup modal dan menampilkan alasan (Q-092)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    post.mockImplementationOnce(() => fail("device_approval_pending", "Menunggu izin pengawas."));
    post.mockImplementationOnce(() =>
      fail("device_request_rejected", "Permintaan ditolak pengawas.", {
        reason: "Perangkat tidak dikenal",
      }),
    );
    renderLogin();
    fillAndSubmit();
    await screen.findByText(i18n.t("auth.waiting.title"));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RETRY_MS);
    });
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Permintaan ditolak pengawas.");
    expect(alert.textContent).toContain(
      i18n.t("auth.login.reason", { reason: "Perangkat tidak dikenal" }),
    );
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("device_request_rejected tanpa alasan hanya menampilkan pesan", async () => {
    post.mockImplementation(() =>
      fail("device_request_rejected", "Permintaan ditolak pengawas.", { reason: " " }),
    );
    renderLogin();
    fillAndSubmit();
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toBe("Permintaan ditolak pengawas.");
  });

  it("login_reset_unavailable menampilkan pesan untuk menghubungi pengawas", async () => {
    post.mockImplementationOnce(() => fail("account_in_use", "Akun ini sedang aktif."));
    post.mockImplementationOnce(() =>
      fail("login_reset_unavailable", "Tidak ada ujian hari ini. Hubungi pengawas."),
    );
    renderLogin();
    fillAndSubmit();
    await screen.findByRole("dialog");
    fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.reset.request") }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Hubungi pengawas.");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("galat jaringan saat menunggu tetap mencoba ulang", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    post.mockImplementationOnce(() => fail("device_approval_pending", "Menunggu izin pengawas."));
    post.mockImplementationOnce(() => Promise.reject(new TypeError("jaringan putus")));
    post.mockImplementationOnce(ok);
    renderLogin();
    fillAndSubmit();
    await screen.findByText(i18n.t("auth.waiting.title"));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RETRY_MS);
    });
    expect(screen.getByRole("dialog")).toBeDefined();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(RETRY_MS);
    });
    await screen.findByTestId("beranda");
  });
});
