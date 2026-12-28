// Sesi di memori (FE §8): access token hanya di Zustand tanpa persist; refresh token ada di cookie
// `HttpOnly` yang tidak terbaca JavaScript.
import { create } from "zustand";

import type { components } from "@/shared/types/api";

export type SessionUser = components["schemas"]["UserResponse"];
export type TokenResponse = components["schemas"]["TokenResponse"];

/**
 * Alasan sesi diakhiri: dari server lewat WebSocket (FE §8, PRD 7.3), atau sesi impersonasi yang
 * habis waktunya atau ditolak server (PLT-04, Q-107).
 */
export type EndedReason = "force_logout" | "kick" | "impersonation_ended";

type SessionState = {
  accessToken: string | null;
  user: SessionUser | null;
  /** Klaim `sid` access token (BE §8.3), untuk mencocokkan `force_logout.data.session_id`. */
  sessionId: string | null;
  /** Kunci izin efektif dari `GET /auth/me` (FE §9, Q-043); `null` = belum dimuat. */
  permissions: ReadonlySet<string> | null;
  /** Sesi diakhiri server; dialog penjelasan tampil sebelum ke `/login`. */
  ended: EndedReason | null;
  /** Sesi impersonasi (Q-101, Q-107): token dari konsol, tanpa refresh token. */
  impersonating: boolean;
  setTokens: (tokens: TokenResponse) => void;
  /** Token impersonasi dari konsol; `user` diisi dari `GET /auth/me` lewat `setUser`. */
  startImpersonation: (accessToken: string) => void;
  setUser: (user: SessionUser) => void;
  setPermissions: (keys: Iterable<string>) => void;
  end: (reason: EndedReason) => void;
  clear: () => void;
};

/**
 * Klaim teks dari payload JWT. Tanda tangan tidak diperiksa: nilai ini hanya dipakai untuk mengenali
 * event milik sesi sendiri (`sid`) dan menamai database ujian (`tid`), bukan untuk keputusan
 * keamanan.
 */
export function claimOf(token: string, name: "sid" | "tid"): string | null {
  const payload = token.split(".")[1];
  if (!payload) return null;
  try {
    const base64 = payload.replace(/-/g, "+").replace(/_/g, "/");
    const claims: unknown = JSON.parse(atob(base64.padEnd(Math.ceil(base64.length / 4) * 4, "=")));
    if (typeof claims !== "object" || claims === null) return null;
    const value = (claims as Record<string, unknown>)[name];
    return typeof value === "string" ? value : null;
  } catch {
    return null;
  }
}

export const useSession = create<SessionState>()((set) => ({
  accessToken: null,
  user: null,
  sessionId: null,
  permissions: null,
  ended: null,
  impersonating: false,
  setTokens: (tokens) =>
    set({
      accessToken: tokens.access_token,
      user: tokens.user,
      sessionId: claimOf(tokens.access_token, "sid"),
      ended: null,
      impersonating: false,
    }),
  startImpersonation: (accessToken) =>
    set({
      accessToken,
      user: null,
      sessionId: claimOf(accessToken, "sid"),
      permissions: null,
      ended: null,
      impersonating: true,
    }),
  setUser: (user) => set({ user }),
  setPermissions: (keys) => set({ permissions: new Set(keys) }),
  end: (reason) => set({ ended: reason }),
  clear: () =>
    set({
      accessToken: null,
      user: null,
      sessionId: null,
      permissions: null,
      ended: null,
      impersonating: false,
    }),
}));
