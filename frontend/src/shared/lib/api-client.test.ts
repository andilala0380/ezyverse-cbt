import { afterEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";

import { ApiError, createApiClient, errorMessage } from "./api-client";
import { useSession } from "./session";

const TOKENS = {
  access_token: "baru",
  token_type: "Bearer",
  expires_in: 900,
  user: { id: "u1", username: "guru1", role: "guru" },
  role_switch_required: false,
};

function json(status: number, body: unknown): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

const BOOTSTRAP = { kind: "tenant", build_version: "1" };
const EXPIRED = { code: "token_expired", message: "Sesi Anda telah berakhir.", details: {} };

afterEach(() => {
  useSession.getState().clear();
  void i18n.changeLanguage("id");
});

describe("api-client", () => {
  it("menyisipkan Authorization, Accept-Language, dan X-Client-Version", async () => {
    useSession.setState({ accessToken: "lama" });
    void i18n.changeLanguage("en");
    const seen: Request[] = [];
    const api = createApiClient(async (req) => {
      seen.push(req);
      return json(200, BOOTSTRAP);
    });
    const { data } = await api.GET("/api/v1/bootstrap");
    expect(data).toEqual(BOOTSTRAP);
    expect(seen[0]?.headers.get("Authorization")).toBe("Bearer lama");
    expect(seen[0]?.headers.get("Accept-Language")).toBe("en");
    expect(seen[0]?.headers.get("X-Client-Version")).toBe(__APP_VERSION__);
  });

  it("401 token_expired: satu refresh untuk request bersamaan, lalu request diulang", async () => {
    useSession.setState({ accessToken: "lama" });
    let refreshes = 0;
    const fetchImpl = vi.fn(async (req: Request) => {
      if (new URL(req.url).pathname === "/api/v1/auth/refresh") {
        refreshes += 1;
        await new Promise((r) => setTimeout(r, 10));
        return json(200, TOKENS);
      }
      return req.headers.get("Authorization") === "Bearer baru"
        ? json(200, BOOTSTRAP)
        : json(401, EXPIRED);
    });
    const api = createApiClient(fetchImpl);
    const [a, b] = await Promise.all([api.GET("/api/v1/bootstrap"), api.GET("/api/v1/bootstrap")]);
    expect(a.data).toEqual(BOOTSTRAP);
    expect(b.data).toEqual(BOOTSTRAP);
    expect(refreshes).toBe(1);
    expect(useSession.getState().accessToken).toBe("baru");
    expect(useSession.getState().user?.username).toBe("guru1");
  });

  it("impersonasi: 401 tidak memicu refresh dan mengakhiri sesi impersonasi (Q-107)", async () => {
    useSession.getState().startImpersonation("tok-imp");
    const fetchImpl = vi.fn(async () => json(401, EXPIRED));
    const api = createApiClient(fetchImpl);
    await expect(api.GET("/api/v1/auth/me")).rejects.toBeInstanceOf(ApiError);
    expect(fetchImpl).toHaveBeenCalledTimes(1);
    expect(useSession.getState().ended).toBe("impersonation_ended");
  });

  it("refresh gagal: sesi dikosongkan dan galat asli dilempar", async () => {
    useSession.setState({ accessToken: "lama" });
    const api = createApiClient(async (req) =>
      new URL(req.url).pathname === "/api/v1/auth/refresh"
        ? json(401, { code: "session_revoked", message: "x", details: {} })
        : json(401, EXPIRED),
    );
    await expect(api.GET("/api/v1/bootstrap")).rejects.toMatchObject({
      status: 401,
      code: "token_expired",
    });
    expect(useSession.getState().accessToken).toBeNull();
  });

  it("401 selain token_expired tidak memicu refresh", async () => {
    const fetchImpl = vi.fn(async () =>
      json(401, { code: "session_revoked", message: "Sesi dicabut.", details: {} }),
    );
    const api = createApiClient(fetchImpl);
    await expect(api.GET("/api/v1/bootstrap")).rejects.toBeInstanceOf(ApiError);
    expect(fetchImpl).toHaveBeenCalledTimes(1);
  });

  it("amplop galat menjadi ApiError bertipe", async () => {
    const api = createApiClient(async () =>
      json(422, {
        code: "validation_failed",
        message: "Data tidak valid.",
        details: { fields: {} },
      }),
    );
    const error = await api
      .POST("/api/v1/auth/login", { body: { username: "a" } })
      .catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({
      status: 422,
      code: "validation_failed",
      details: { fields: {} },
    });
    expect(errorMessage(error)).toBe("Data tidak valid.");
  });

  it("Retry-After dibaca sebagai detik pada ApiError", async () => {
    const limited = { code: "token_rate_limited", message: "Terlalu banyak.", details: {} };
    const api = createApiClient(
      async () =>
        new Response(JSON.stringify(limited), {
          status: 429,
          headers: { "Content-Type": "application/json", "Retry-After": "120" },
        }),
    );
    const error = await api.GET("/api/v1/bootstrap").catch((e: unknown) => e);
    expect(error).toMatchObject({ status: 429, code: "token_rate_limited", retryAfter: 120 });
    const plain = createApiClient(async () => json(422, limited));
    const other = await plain.GET("/api/v1/bootstrap").catch((e: unknown) => e);
    expect(other).toMatchObject({ retryAfter: null });
  });

  it("respons tanpa amplop menjadi internal_error dengan teks katalog", async () => {
    const api = createApiClient(async () => new Response("Bad Gateway", { status: 502 }));
    const error = await api.GET("/api/v1/bootstrap").catch((e: unknown) => e);
    expect(error).toMatchObject({ status: 502, code: "internal_error" });
    expect(errorMessage(error)).toBe(i18n.t("errors.internal_error"));
    expect(errorMessage(new Error("x"))).toBe(i18n.t("errors.internal_error"));
  });
});
