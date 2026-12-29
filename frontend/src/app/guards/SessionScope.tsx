// Batas sesi tenant (FE §8, §9): memuat `me` (izin efektif) sebelum halaman tampil, menyambung
// realtime, dan menangani sesi yang diakhiri server (`force_logout`/`kick`).
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { Outlet, useNavigate } from "react-router";

import { LoadFailedPage } from "@/areas/public/StatusPages";
import { ApiError } from "@/shared/lib/api-client";
import { useMe } from "@/shared/lib/me";
import {
  RealtimeContext,
  sessionAction,
  useRealtime,
  type ServerEvent,
} from "@/shared/lib/realtime";
import { exitFullscreen, releaseWakeLock } from "@/shared/lib/screen";
import { useSession } from "@/shared/lib/session";
import { finishSessionTasks } from "@/shared/lib/session-ending";

import { Loading } from "./Loading";
import { SessionEndedDialog } from "./SessionEndedDialog";

export function SessionScope() {
  const me = useMe();
  const ended = useSession((s) => s.ended);
  // Token impersonasi ditolak `/ws/ticket` (403, Q-105): realtime tidak disambung.
  const impersonating = useSession((s) => s.impersonating);
  const client = useQueryClient();
  const navigate = useNavigate();
  const ending = useRef(false);

  const realtime = useRealtime(
    (event: ServerEvent) => {
      const action = sessionAction(event, useSession.getState().sessionId);
      if (action === "authz_changed") {
        void client.invalidateQueries();
      } else if (action && !ending.current) {
        ending.current = true;
        void exitFullscreen();
        void releaseWakeLock();
        // Jawaban yang tertunda dikirim dulu, paling lama 3 detik (STU-06).
        void finishSessionTasks().then(() => {
          ending.current = false;
          useSession.getState().end(action);
        });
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
  if (me.data) {
    return (
      <RealtimeContext value={realtime}>
        <Outlet />
      </RealtimeContext>
    );
  }
  if (me.isError && !revoked) return <LoadFailedPage onRetry={() => void me.refetch()} />;
  return <Loading />;
}
