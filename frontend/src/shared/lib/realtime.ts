// Sambungan realtime aplikasi (FE §10) di atas `ws-client`: format kabel Q-044 (frame klien
// `{type, topic}`, event server `{type, tenant_id, topic, seq, at, data}`, BE §11.4) dan tiket
// `POST /api/v1/ws/ticket` (Q-087).
import { useEffect, useRef } from "react";

import { api } from "@/shared/lib/api-client";
import type { EndedReason } from "@/shared/lib/session";
import { WsClient, type WsCodec } from "@/shared/lib/ws-client";

/** Event server yang diteruskan ke aplikasi. */
export type ServerEvent = { type: string; data: unknown };

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export const wsCodec: WsCodec = {
  encode: (frame) =>
    JSON.stringify(
      frame.kind === "ping" ? { type: "ping" } : { type: frame.kind, topic: frame.topic },
    ),
  decode: (raw) => {
    let msg: unknown;
    try {
      msg = JSON.parse(raw);
    } catch {
      return null;
    }
    if (!isRecord(msg) || typeof msg.type !== "string") return null;
    if (msg.type === "reconnect_hint") return { kind: "reconnect_hint" };
    // Balasan `error` (Q-088) tidak punya `seq` dan tidak diteruskan; `progress_batch` membawa null.
    if (typeof msg.topic !== "string") return null;
    if (typeof msg.seq !== "number" && msg.seq !== null) return null;
    const event: ServerEvent = { type: msg.type, data: msg.data ?? {} };
    return { kind: "event", topic: msg.topic, seq: msg.seq, event };
  },
};

/** URL WebSocket dengan tiket sekali pakai (FE §10.1 langkah 1–2). */
export async function ticketUrl(): Promise<string> {
  const { data } = await api.POST("/api/v1/ws/ticket");
  if (!data) throw new Error("respons /ws/ticket kosong");
  const scheme = location.protocol === "https:" ? "wss" : "ws";
  return `${scheme}://${location.host}/ws?ticket=${encodeURIComponent(data.ticket)}`;
}

/**
 * Tindakan sesi untuk sebuah event (FE §8, §9). `force_logout` dikirim ke semua koneksi pengguna,
 * jadi hanya berlaku bila `data.session_id` = sesi ini; `kick` berlaku untuk semua perangkatnya.
 */
export function sessionAction(
  event: ServerEvent,
  sessionId: string | null,
): EndedReason | "authz_changed" | null {
  switch (event.type) {
    case "force_logout": {
      const target = isRecord(event.data) ? event.data.session_id : undefined;
      return sessionId !== null && target === sessionId ? "force_logout" : null;
    }
    case "kick":
      return "kick";
    case "authz_changed":
      return "authz_changed";
    default:
      return null;
  }
}

/**
 * Menyambung WebSocket selama `active`. Server mengikutkan kanal pengguna dan staf secara otomatis
 * (FE §10.2); heartbeat sekaligus presence yang dipakai aturan satu perangkat (PRD AUTH-03).
 */
export function useRealtime(onEvent: (event: ServerEvent) => void, active: boolean): void {
  const handler = useRef(onEvent);
  useEffect(() => {
    handler.current = onEvent;
  });
  useEffect(() => {
    if (!active) return;
    const client = new WsClient({
      codec: wsCodec,
      connectUrl: ticketUrl,
      onEvent: (_topic, event) => handler.current(event as ServerEvent),
      // Belum ada topik yang dilanggani klien; snapshot per topik ditambahkan bersama topiknya.
      onSnapshot: () => undefined,
    });
    client.start();
    return () => client.stop();
  }, [active]);
}
