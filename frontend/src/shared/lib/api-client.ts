// Klien REST (FE §7.1): `openapi-fetch` dengan tipe hasil `pnpm gen:api`.
// - Menyisipkan `Authorization`, `Accept-Language`, dan `X-Client-Version` (FE §12).
// - 401 `token_expired` → refresh sekali (single-flight) lalu request diulang. Saat impersonasi
//   tidak ada refresh token (Q-101): 401 berarti sesi impersonasi selesai (Q-107).
// - Respons galat diubah menjadi `ApiError` dari amplop `{code, message, details}` (BE §7.1),
//   beserta `Retry-After` (detik) untuk galat 429.
// `Idempotency-Key` menyusul saat OpenAPI menandai operasi idempoten.
import createClient from "openapi-fetch";

import { i18n } from "@/shared/i18n";
import { useSession } from "@/shared/lib/session";
import type { components, paths } from "@/shared/types/api";

export type ErrorCode = components["schemas"]["ErrorEnvelope"]["code"];
type ErrorEnvelope = components["schemas"]["ErrorEnvelope"];

const REFRESH_PATH = "/api/v1/auth/refresh";

export class ApiError extends Error {
  readonly status: number;
  readonly code: ErrorCode;
  readonly details: Record<string, unknown>;
  /** Detik dari header `Retry-After`, atau `null` bila tidak ada atau bukan angka. */
  readonly retryAfter: number | null;

  constructor(status: number, envelope: ErrorEnvelope, retryAfter: number | null = null) {
    super(envelope.message);
    this.name = "ApiError";
    this.status = status;
    this.code = envelope.code;
    this.details = envelope.details;
    this.retryAfter = retryAfter;
  }
}

function retryAfterSeconds(response: Response): number | null {
  const value = response.headers.get("Retry-After");
  if (value === null || !/^\d+$/.test(value.trim())) return null;
  return Number(value.trim());
}

function isEnvelope(value: unknown): value is ErrorEnvelope {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  return typeof v.code === "string" && typeof v.message === "string";
}

async function readEnvelope(response: Response): Promise<ErrorEnvelope> {
  const body: unknown = await response
    .clone()
    .json()
    .catch(() => null);
  if (isEnvelope(body)) {
    return { code: body.code, message: body.message, details: body.details ?? {} };
  }
  // Galat tanpa amplop (misalnya proxy): dipetakan ke `internal_error` dengan teks katalog.
  return { code: "internal_error", message: i18n.t("errors.internal_error"), details: {} };
}

/** Pesan galat untuk ditampilkan: pesan server, atau kunci `errors.<code>` bila pesan kosong. */
export function errorMessage(error: unknown): string {
  if (error instanceof ApiError) return error.message || i18n.t(`errors.${error.code}`);
  return i18n.t("errors.internal_error");
}

type Fetch = (request: Request) => Promise<Response>;

let refreshing: Promise<boolean> | null = null;

/**
 * `POST /auth/refresh` dengan cookie refresh. Pemanggil bersamaan berbagi satu request.
 * Gagal → sesi dikosongkan dan `false`.
 */
export function refreshSession(fetchImpl: Fetch = (r) => fetch(r)): Promise<boolean> {
  refreshing ??= (async () => {
    try {
      const response = await fetchImpl(
        withHeaders(new Request(new URL(REFRESH_PATH, location.origin), { method: "POST" })),
      );
      if (!response.ok) {
        useSession.getState().clear();
        return false;
      }
      useSession.getState().setTokens(await response.json());
      return true;
    } catch {
      useSession.getState().clear();
      return false;
    } finally {
      refreshing = null;
    }
  })();
  return refreshing;
}

function withHeaders(request: Request): Request {
  const token = useSession.getState().accessToken;
  if (token) request.headers.set("Authorization", `Bearer ${token}`);
  request.headers.set("Accept-Language", i18n.language === "en" ? "en" : "id");
  request.headers.set("X-Client-Version", __APP_VERSION__);
  return request;
}

/** `fetch` untuk openapi-fetch: header, refresh sekali, dan galat bertipe. */
export function authFetch(fetchImpl: Fetch = (r) => fetch(r)): Fetch {
  return async (request) => {
    const retry = request.clone();
    let response = await fetchImpl(withHeaders(request));
    const isRefresh = new URL(request.url).pathname === REFRESH_PATH;
    const session = useSession.getState();
    if (response.status === 401 && session.impersonating) {
      session.end("impersonation_ended");
    } else if (response.status === 401 && !isRefresh) {
      const envelope = await readEnvelope(response);
      if (envelope.code === "token_expired" && (await refreshSession(fetchImpl))) {
        response = await fetchImpl(withHeaders(retry));
      }
    }
    if (!response.ok) {
      throw new ApiError(
        response.status,
        await readEnvelope(response),
        retryAfterSeconds(response),
      );
    }
    return response;
  };
}

export function createApiClient(fetchImpl?: Fetch) {
  return createClient<paths>({ baseUrl: location.origin, fetch: authFetch(fetchImpl) });
}

export const api = createApiClient();
