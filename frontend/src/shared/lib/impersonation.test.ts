import { afterEach, describe, expect, it, vi } from "vitest";

import {
  impersonationUrl,
  openImpersonationTab,
  READY_MESSAGE,
  receiveImpersonation,
  TOKEN_MESSAGE,
} from "./impersonation";

const CONSOLE = "https://admin.goschool.id/platform/tenants";
const TENANT_ORIGIN = "https://sekolah-a.goschool.id";
const TOKEN = { access_token: "tok-imp", ends_at: "2026-12-18T10:00:00Z" };

/** Jendela tiruan: `message` dikirim lewat `dispatch`, pesan keluar dicatat di `postMessage`. */
function fakeWindow(href: string, opener: Window | null = null) {
  const target = new EventTarget();
  const win = {
    location: { href },
    opener,
    addEventListener: target.addEventListener.bind(target),
    removeEventListener: target.removeEventListener.bind(target),
    postMessage: vi.fn(),
    open: vi.fn(),
    close: vi.fn(),
    dispatch(data: unknown, origin: string, source: unknown) {
      target.dispatchEvent(new MessageEvent("message", { data, origin, source: source as Window }));
    },
  };
  return win;
}

afterEach(() => vi.restoreAllMocks());

describe("serah token impersonasi (PLT-04, Q-107 a)", () => {
  it("URL tab tenant mengikuti protokol dan port konsol, tanpa token", () => {
    expect(impersonationUrl("sekolah-a.goschool.id", CONSOLE)).toBe(
      "https://sekolah-a.goschool.id/impersonate",
    );
    expect(impersonationUrl("sekolah-a.goschool.id", "http://admin.goschool.id:8080/x")).toBe(
      "http://sekolah-a.goschool.id:8080/impersonate",
    );
  });

  it("konsol: token hanya dikirim ke tab yang dibuka, setelah tab itu siap, ke origin tenant", () => {
    const tab = fakeWindow(`${TENANT_ORIGIN}/impersonate`);
    const consoleWin = fakeWindow(CONSOLE);
    consoleWin.open.mockReturnValue(tab);

    const handoff = openImpersonationTab("sekolah-a.goschool.id", consoleWin as unknown as Window);
    expect(consoleWin.open).toHaveBeenCalledWith(`${TENANT_ORIGIN}/impersonate`, "_blank");
    handoff?.deliver(TOKEN);
    expect(tab.postMessage).not.toHaveBeenCalled();

    // Pesan "siap" dari origin atau jendela lain diabaikan.
    consoleWin.dispatch({ type: READY_MESSAGE }, "https://jahat.example", tab);
    consoleWin.dispatch({ type: READY_MESSAGE }, TENANT_ORIGIN, {});
    expect(tab.postMessage).not.toHaveBeenCalled();

    consoleWin.dispatch({ type: READY_MESSAGE }, TENANT_ORIGIN, tab);
    expect(tab.postMessage).toHaveBeenCalledExactlyOnceWith(
      { type: TOKEN_MESSAGE, ...TOKEN },
      TENANT_ORIGIN,
    );
    consoleWin.dispatch({ type: READY_MESSAGE }, TENANT_ORIGIN, tab);
    expect(tab.postMessage).toHaveBeenCalledTimes(1);
  });

  it("konsol: gagal memulai menutup tab tanpa mengirim token; popup diblokir = null", () => {
    const tab = fakeWindow(`${TENANT_ORIGIN}/impersonate`);
    const consoleWin = fakeWindow(CONSOLE);
    consoleWin.open.mockReturnValue(tab);
    const handoff = openImpersonationTab("sekolah-a.goschool.id", consoleWin as unknown as Window);
    handoff?.cancel();
    consoleWin.dispatch({ type: READY_MESSAGE }, TENANT_ORIGIN, tab);
    expect(tab.close).toHaveBeenCalled();
    expect(tab.postMessage).not.toHaveBeenCalled();

    consoleWin.open.mockReturnValue(null);
    expect(openImpersonationTab("sekolah-a.goschool.id", consoleWin as unknown as Window)).toBe(
      null,
    );
  });

  it("tenant: mengirim siap ke origin konsol dan menerima token hanya dari konsol", () => {
    const opener = fakeWindow(CONSOLE);
    const tab = fakeWindow(`${TENANT_ORIGIN}/impersonate`, opener as unknown as Window);
    const onToken = vi.fn();

    receiveImpersonation("admin.goschool.id", onToken, tab as unknown as Window);
    expect(opener.postMessage).toHaveBeenCalledWith(
      { type: READY_MESSAGE },
      "https://admin.goschool.id",
    );

    tab.dispatch({ type: TOKEN_MESSAGE, ...TOKEN }, "https://jahat.example", opener);
    tab.dispatch({ type: TOKEN_MESSAGE, ...TOKEN }, "https://admin.goschool.id", {});
    tab.dispatch({ type: TOKEN_MESSAGE, access_token: "" }, "https://admin.goschool.id", opener);
    expect(onToken).not.toHaveBeenCalled();

    tab.dispatch({ type: TOKEN_MESSAGE, ...TOKEN }, "https://admin.goschool.id", opener);
    expect(onToken).toHaveBeenCalledExactlyOnceWith(TOKEN);
    expect(tab.opener).toBe(null);
  });

  it("tenant: tab yang tidak dibuka konsol tidak menunggu token", () => {
    const tab = fakeWindow(`${TENANT_ORIGIN}/impersonate`);
    const onToken = vi.fn();
    const stop = receiveImpersonation("admin.goschool.id", onToken, tab as unknown as Window);
    stop();
    expect(onToken).not.toHaveBeenCalled();
  });
});
