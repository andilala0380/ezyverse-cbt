// Sesi di memori (FE §8): access token hanya di Zustand tanpa persist; refresh token ada di cookie
// `HttpOnly` yang tidak terbaca JavaScript.
import { create } from "zustand";

import type { components } from "@/shared/types/api";

export type SessionUser = components["schemas"]["UserResponse"];
export type TokenResponse = components["schemas"]["TokenResponse"];

type SessionState = {
  accessToken: string | null;
  user: SessionUser | null;
  /** Kunci izin efektif dari `GET /auth/me` (FE §9, Q-043); `null` = belum dimuat. */
  permissions: ReadonlySet<string> | null;
  setTokens: (tokens: TokenResponse) => void;
  setPermissions: (keys: Iterable<string>) => void;
  clear: () => void;
};

export const useSession = create<SessionState>()((set) => ({
  accessToken: null,
  user: null,
  permissions: null,
  setTokens: (tokens) => set({ accessToken: tokens.access_token, user: tokens.user }),
  setPermissions: (keys) => set({ permissions: new Set(keys) }),
  clear: () => set({ accessToken: null, user: null, permissions: null }),
}));
