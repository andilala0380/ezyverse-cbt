// Batas sesi tenant (FE §8, §9): memuat `me` (izin efektif) sebelum halaman tampil, menyambung
// realtime, dan menangani sesi yang diakhiri server (`force_logout`/`kick`).
import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { Outlet, useNavigate } from "react-router";

import { LoadFailedPage } from "@/areas/public/StatusPages";
import { ApiError } from "@/shared/lib/api-client";
import { useMe } from "@/shared/lib/me";
import { sessionAction, useRealtime, type ServerEvent } from "@/shared/lib/realtime";
import { exitFullscreen, releaseWakeLock } from "@/shared/lib/screen";
import { useSession } from "@/shared/lib/session";

import { Loading } from "./Loading";
import { SessionEndedDialog } from "./SessionEndedDialog";

export function SessionScope() {
  const me = useMe();
  const ended = useSession((s) => s.ended);
  // Token impersonasi ditolak `/ws/ticket` (403, Q-105): realtime tidak disambung.
  const impersonating = useSession((s) => s.impersonating);
  const client = useQueryClient();
  const navigate = useNavigate();

  useRealtime(
    (event: ServerEvent) => {
      const action = sessionAction(event, useSession.getState().sessionId);
      if (action === "authz_changed") {
        void client.invalidateQueries();
      } else if (action) {
        // Pengiriman antrean jawaban tertunda menyusul di F1-13 (Q-091).
        void exitFullscreen();
        void releaseWakeLock();
        useSession.getState().end(action);
      }
    },
    ended === null && !impersonating,
  );

  const revoked = me.error instanceof ApiError && me.error.status === 401;
  useEffect(() => {
    // Sesi dicabut atau token tidak sah: kosongkan sesi, `RequireAuth` mengarahkan ke `/login`.
    if (revoked) useSession.getState().clear();
  }, [revoked]);

  if (ended) {
    return (
      <SessionEndedDialog
        reason={ended}
        onConfirm={() => {
          // Sesi impersonasi selesai: tab konsol ditutup bila bisa; bila tidak, `/impersonate`
          // meminta pengguna menutupnya. Tidak ke `/login` tenant (Q-107).
          const target = impersonating ? "/impersonate" : "/login";
          if (impersonating) window.close();
          // Pindah dulu agar `RequireAuth` tidak mencoba memulihkan sesi yang baru diakhiri.
          void Promise.resolve(navigate(target, { replace: true })).then(() => {
            client.clear();
            useSession.getState().clear();
          });
        }}
      />
    );
  }
  if (me.data) return <Outlet />;
  if (me.isError && !revoked) return <LoadFailedPage onRetry={() => void me.refetch()} />;
  return <Loading />;
}
