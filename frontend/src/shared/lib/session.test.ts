import { afterEach, describe, expect, it } from "vitest";

import { claimOf, useSession } from "./session";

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
    expect(claimOf(jwt({ sid: SID, sub: "u1", x: "~~~?" }), "sid")).toBe(SID);
  });

  it("token rusak atau tanpa sid → null", () => {
    expect(claimOf("bukan-jwt", "sid")).toBeNull();
    expect(claimOf("a.%%%.c", "sid")).toBeNull();
    expect(claimOf(jwt({ sub: "u1" }), "sid")).toBeNull();
    expect(claimOf(jwt({ sid: 7 }), "sid")).toBeNull();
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
