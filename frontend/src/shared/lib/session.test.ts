import { afterEach, describe, expect, it } from "vitest";

import { sessionIdOf, useSession } from "./session";

const SID = "0193a000-0000-7000-8000-00000000c001";

/** JWT sintetis tanpa tanda tangan sah; hanya payload yang dibaca klien. */
function jwt(claims: Record<string, unknown>): string {
  const b64url = (value: string) =>
    btoa(value).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  return `${b64url('{"alg":"HS256"}')}.${b64url(JSON.stringify(claims))}.tanda-tangan`;
}

afterEach(() => useSession.getState().clear());

describe("session", () => {
  it("membaca klaim sid dari payload base64url", () => {
    // Karakter `~` menghasilkan `-`/`_` di base64url.
    expect(sessionIdOf(jwt({ sid: SID, sub: "u1", x: "~~~?" }))).toBe(SID);
  });

  it("token rusak atau tanpa sid → null", () => {
    expect(sessionIdOf("bukan-jwt")).toBeNull();
    expect(sessionIdOf("a.%%%.c")).toBeNull();
    expect(sessionIdOf(jwt({ sub: "u1" }))).toBeNull();
    expect(sessionIdOf(jwt({ sid: 7 }))).toBeNull();
  });

  it("setTokens mengisi sessionId; end lalu clear mengosongkan semua", () => {
    const store = useSession.getState();
    store.setTokens({
      access_token: jwt({ sid: SID }),
      token_type: "Bearer",
      expires_in: 900,
      user: { id: "u1", username: "siswa1", role: "siswa" },
      role_switch_required: false,
    });
    expect(useSession.getState().sessionId).toBe(SID);
    store.end("force_logout");
    expect(useSession.getState().ended).toBe("force_logout");
    expect(useSession.getState().accessToken).not.toBeNull();
    store.clear();
    const { accessToken, sessionId, ended, permissions } = useSession.getState();
    expect([accessToken, sessionId, ended, permissions]).toEqual([null, null, null, null]);
  });
});
