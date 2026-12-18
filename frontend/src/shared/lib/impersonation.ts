// Serah access token impersonasi dari konsol platform ke host tenant (PLT-04, Q-107 a).
//
// Konsol membuka tab `/impersonate` di host tenant dengan `window.open`; halaman itu mengirim pesan
// "siap" ke `window.opener`, lalu konsol membalas token dengan `targetOrigin` = origin tenant.
// Halaman tenant hanya menerima token dari origin host konsol (`GET /bootstrap`). Token tidak
// pernah masuk URL, riwayat browser, atau `Referer`. Konsol dan host tenant memakai protokol dan
// port yang sama, sehingga origin pasangan dibentuk dari origin halaman sendiri.

export const READY_MESSAGE = "ezcbt:impersonation:ready";
export const TOKEN_MESSAGE = "ezcbt:impersonation:token";

export type ImpersonationToken = { access_token: string; ends_at: string };

/** Origin `host` dengan protokol dan port halaman ini. */
export function originOf(host: string, from: string = location.href): string {
  const url = new URL(from);
  url.hostname = host;
  return url.origin;
}

/** URL halaman serah token di host tenant `defaultHost` (subdomain bawaan, PRD 4.3). */
export function impersonationUrl(defaultHost: string, from: string = location.href): string {
  return new URL("/impersonate", originOf(defaultHost, from)).href;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function parseToken(data: unknown): ImpersonationToken | null {
  if (!isRecord(data) || data.type !== TOKEN_MESSAGE) return null;
  const { access_token: token, ends_at: endsAt } = data;
  if (typeof token !== "string" || !token || typeof endsAt !== "string") return null;
  return { access_token: token, ends_at: endsAt };
}

export type ImpersonationHandoff = {
  /** Token dari `POST /platform/tenants/:id/impersonate`; dikirim begitu tab tenant siap. */
  deliver: (token: ImpersonationToken) => void;
  /** Impersonasi gagal dimulai: tab ditutup tanpa token. */
  cancel: () => void;
};

/**
 * Sisi konsol. Dipanggil langsung di handler klik agar tab tidak diblokir pemblokir popup, sebelum
 * token terbit. `null` bila browser menolak membuka tab.
 */
export function openImpersonationTab(
  defaultHost: string,
  win: Window = window,
): ImpersonationHandoff | null {
  const url = impersonationUrl(defaultHost, win.location.href);
  const origin = new URL(url).origin;
  // Tanpa `noopener`: halaman tenant butuh `window.opener` untuk meminta token.
  const tab = win.open(url, "_blank");
  if (!tab) return null;

  let ready = false;
  let token: ImpersonationToken | null = null;
  const stop = () => win.removeEventListener("message", onMessage);
  const send = () => {
    if (!ready || !token) return;
    tab.postMessage({ type: TOKEN_MESSAGE, ...token }, origin);
    token = null;
    stop();
  };
  function onMessage(event: MessageEvent) {
    if (event.source !== tab || event.origin !== origin) return;
    if (!isRecord(event.data) || event.data.type !== READY_MESSAGE) return;
    ready = true;
    send();
  }
  win.addEventListener("message", onMessage);

  return {
    deliver: (next) => {
      token = next;
      send();
    },
    cancel: () => {
      token = null;
      stop();
      tab.close();
    },
  };
}

/**
 * Sisi tenant. Mengirim "siap" ke pembuka tab dan menerima token hanya dari origin host konsol.
 * Mengembalikan fungsi pembersih; tidak melakukan apa pun bila tab tidak dibuka dari konsol.
 */
export function receiveImpersonation(
  consoleHost: string,
  onToken: (token: ImpersonationToken) => void,
  win: Window = window,
): () => void {
  const opener = win.opener as Window | null;
  if (!opener) return () => undefined;
  const consoleOrigin = originOf(consoleHost, win.location.href);

  function onMessage(event: MessageEvent) {
    if (event.source !== opener || event.origin !== consoleOrigin) return;
    const token = parseToken(event.data);
    if (!token) return;
    win.removeEventListener("message", onMessage);
    // Hubungan dengan tab konsol diputus setelah token diterima.
    win.opener = null;
    onToken(token);
  }
  win.addEventListener("message", onMessage);
  opener.postMessage({ type: READY_MESSAGE }, consoleOrigin);
  return () => win.removeEventListener("message", onMessage);
}
