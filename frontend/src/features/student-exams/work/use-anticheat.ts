// Deteksi anti-cheat selama halaman pengerjaan terbuka (PRD AC-01, AC-04; FE §11.5; Q-152 a).
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";

import {
  blockShortcuts,
  type ViolationType,
  watchDepartures,
  watchFocusIndicators,
} from "@/shared/lib/anticheat";
import { holdWakeLock, releaseWakeLock } from "@/shared/lib/screen";
import { onSessionEnding } from "@/shared/lib/session-ending";

import type { ReportQueue, ReportView } from "./report-queue";

export type Warning = {
  type: ViolationType;
  /** Hitungan server; `null` selama belum terkirim. */
  strikes: { count: number; limit: number } | null;
};

export type AntiCheat = {
  warning: Warning | null;
  dismiss: () => void;
  /** Ekstensi pemalsu fokus ditemukan dan pemberitahuannya belum ditutup. */
  spoofed: boolean;
  closeSpoofed: () => void;
  stopped: ReportView["stopped"];
};

/** `active`: siswa sedang mengerjakan, bukan sedang mengumpulkan atau belum masuk. */
export function useAntiCheat(reports: ReportQueue, active: boolean): AntiCheat {
  const { strikes, stopped } = useSyncExternalStore(reports.subscribe, reports.getView);
  const [last, setLast] = useState<{ id: string; type: ViolationType } | null>(null);
  const [spoofed, setSpoofed] = useState(false);
  const spoofedSeen = useRef(new Set<string>());

  useEffect(() => {
    reports.start();
    return () => reports.stop();
  }, [reports]);

  const watching = active && stopped === null;
  useEffect(() => {
    if (!watching) return;
    const stops = [
      blockShortcuts(),
      watchDepartures((type, at) => setLast({ id: reports.add("violation", type, at), type })),
      watchFocusIndicators((type, at) => {
        reports.add("indicator", type, at);
        if (type === "focus_api_spoofed") setSpoofed(true);
      }, spoofedSeen.current),
    ];
    const stop = () => stops.splice(0).forEach((end) => end());
    // Saat sesi berakhir, aplikasi sendiri yang keluar dari layar penuh (FE §8).
    const unregister = onSessionEnding(() => Promise.resolve(stop()));
    return () => {
      unregister();
      stop();
    };
  }, [watching, reports]);

  useEffect(() => {
    if (!watching) return;
    const hold = () => {
      if (document.visibilityState === "visible") void holdWakeLock();
    };
    hold();
    document.addEventListener("visibilitychange", hold);
    return () => {
      document.removeEventListener("visibilitychange", hold);
      void releaseWakeLock();
    };
  }, [watching]);

  return {
    warning: last && {
      type: last.type,
      strikes: strikes?.id === last.id ? { count: strikes.count, limit: strikes.limit } : null,
    },
    dismiss: useCallback(() => setLast(null), []),
    spoofed,
    closeSpoofed: useCallback(() => setSpoofed(false), []),
    stopped,
  };
}
