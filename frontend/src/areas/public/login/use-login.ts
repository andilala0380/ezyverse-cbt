// Alur login (FE §8; PRD AUTH-03..08, AUTH-11): `POST /auth/login` dengan identitas perangkat, lalu
// kode galat perangkat dipetakan ke modal. Password hanya disimpan di memori selama alur berjalan
// (dibutuhkan untuk *Ajukan Reset Login* dan coba ulang), lalu dibuang.
import { useCallback, useEffect, useRef, useState } from "react";

import { api, ApiError, errorMessage } from "@/shared/lib/api-client";
import { deviceLabel, getDeviceId } from "@/shared/lib/device";
import { useSession } from "@/shared/lib/session";

/** Jeda coba ulang saat menunggu izin pengawas (PRD AUTH-06). */
export const RETRY_MS = 5_000;

/** "Ingat saya" hanya menyimpan username (PRD AUTH-11). */
export const REMEMBER_KEY = "ezcbt_remember_username";

export function rememberedUsername(storage: Storage = localStorage): string {
  return storage.getItem(REMEMBER_KEY) ?? "";
}

export function rememberUsername(
  username: string,
  remember: boolean,
  storage: Storage = localStorage,
) {
  if (remember) storage.setItem(REMEMBER_KEY, username);
  else storage.removeItem(REMEMBER_KEY);
}

export type LoginModal =
  { kind: "reset"; message: string } | { kind: "waiting"; message: string; since: number };

export type LoginError = { message: string; reason?: string };

export type LoginState = { modal: LoginModal | null; error: LoginError | null; pending: boolean };

const IDLE: LoginState = { modal: null, error: null, pending: false };

type Credentials = { username: string; password: string };
type Flags = { request_reset?: boolean; auto_retry?: boolean };

/** Alasan penolakan dari pengawas (Q-092): `details.reason`, string yang boleh kosong. */
function rejectionReason(error: ApiError): string | undefined {
  const reason = error.details.reason;
  return typeof reason === "string" && reason.trim() !== "" ? reason : undefined;
}

/** Galat sementara (jaringan, 5xx): saat menunggu izin, coba ulang tetap berjalan. */
function isTransient(error: unknown): boolean {
  return !(error instanceof ApiError) || error.status >= 500;
}

export function useLogin(onSuccess: () => void) {
  const [state, setState] = useState<LoginState>(IDLE);
  const credentials = useRef<Credentials | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  // Naik setiap kali alur dihentikan, agar respons lama setelah *Batalkan* diabaikan.
  const generation = useRef(0);
  const succeeded = useRef(onSuccess);
  useEffect(() => {
    succeeded.current = onSuccess;
  });

  // Coba ulang memanggil `send` lewat ref karena `send` sendiri yang menjadwalkannya.
  const scheduleRetry = useRef<() => void>(() => undefined);

  const stop = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    generation.current += 1;
  }, []);

  useEffect(() => stop, [stop]);

  const send = useCallback(async (flags: Flags) => {
    const creds = credentials.current;
    if (!creds) return;
    const gen = generation.current;
    setState((s) => ({ ...s, pending: true }));
    try {
      const { data } = await api.POST("/api/v1/auth/login", {
        body: {
          username: creds.username,
          password: creds.password,
          device_id: getDeviceId(),
          device_label: deviceLabel(),
          request_reset: flags.request_reset ?? false,
          auto_retry: flags.auto_retry ?? false,
        },
      });
      if (gen !== generation.current) return;
      if (!data) throw new Error("respons /auth/login kosong");
      credentials.current = null;
      useSession.getState().setTokens(data);
      setState(IDLE);
      succeeded.current();
    } catch (error) {
      if (gen !== generation.current) return;
      const message = errorMessage(error);
      const code = error instanceof ApiError ? error.code : null;
      const retry = () => scheduleRetry.current();
      if (code === "device_approval_pending" || code === "login_reset_pending") {
        setState((s) => ({
          modal:
            s.modal?.kind === "waiting"
              ? { ...s.modal, message }
              : { kind: "waiting", message, since: Date.now() },
          error: null,
          pending: false,
        }));
        retry();
      } else if (isTransient(error) && flags.auto_retry) {
        setState((s) => ({ ...s, pending: false }));
        retry();
      } else if (code === "account_in_use") {
        setState({ modal: { kind: "reset", message }, error: null, pending: false });
      } else {
        // Termasuk `device_request_rejected` (modal tertutup dengan alasannya) dan
        // `login_reset_unavailable` (pesan server meminta menghubungi pengawas).
        credentials.current = null;
        const reason = error instanceof ApiError ? rejectionReason(error) : undefined;
        setState({
          modal: null,
          error: reason ? { message, reason } : { message },
          pending: false,
        });
      }
    }
  }, []);

  useEffect(() => {
    scheduleRetry.current = () => {
      timer.current = setTimeout(() => void send({ auto_retry: true }), RETRY_MS);
    };
  }, [send]);

  const submit = useCallback(
    (username: string, password: string) => {
      stop();
      credentials.current = { username, password };
      void send({});
    },
    [send, stop],
  );

  const requestReset = useCallback(() => {
    stop();
    void send({ request_reset: true });
  }, [send, stop]);

  const cancel = useCallback(() => {
    stop();
    credentials.current = null;
    setState(IDLE);
  }, [stop]);

  return { state, submit, requestReset, cancel };
}
