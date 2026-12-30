// Sambungan realtime aplikasi (FE §10) di atas `ws-client`: format kabel Q-044 (frame klien
// `{type, topic}`, event server `{type, tenant_id, topic, seq, at, data}`, BE §11.4) dan tiket
// `POST /api/v1/ws/ticket` (Q-087).
import {
  createContext,
  use,
  useCallback,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from "react";

import { api } from "@/shared/lib/api-client";
import type { EndedReason } from "@/shared/lib/session";
import { syncTopic, type Applied, type TopicSyncHandle } from "@/shared/lib/topic-sync";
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
    if (typeof msg.topic !== "string") return null;
    if (msg.type === "subscribed") return { kind: "subscribed", topic: msg.topic };
    if (msg.type === "error") return { kind: "rejected", topic: msg.topic };
    // `progress_batch` membawa `seq` null (ADR-0026).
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
 * Klien yang dikembalikan dibagikan lewat [`RealtimeContext`], sehingga satu tab memakai satu soket.
 */
export function useRealtime(onEvent: (event: ServerEvent) => void, active: boolean): WsClient {
  const [client] = useState(() => new WsClient({ codec: wsCodec, connectUrl: ticketUrl }));
  const handle = useEffectEvent((event: unknown) => onEvent(event as ServerEvent));
  useEffect(() => client.listen((event) => handle(event)), [client]);
  useEffect(() => {
    if (!active) return;
    client.start();
    return () => client.stop();
  }, [client, active]);
  return client;
}

/** Sambungan realtime tab ini, dari `SessionScope`. */
export const RealtimeContext = createContext<WsClient | null>(null);

/**
 * Event dari kanal yang diikutkan server (FE §10.2), misalnya kanal pribadi siswa. `onResync`: event
 * mungkin terlewat, jadi data yang tampil perlu dimuat ulang (FE §10.3); `reconnected` bernilai
 * `false` untuk sambungan pertama.
 */
export function useServerEvents(
  onEvent: (event: ServerEvent) => void,
  onResync: (reconnected: boolean) => void,
): void {
  const client = use(RealtimeContext);
  const handle = useEffectEvent((event: unknown) => onEvent(event as ServerEvent));
  const resync = useEffectEvent(onResync);
  useEffect(
    () =>
      client?.listen(
        (event) => handle(event),
        (reconnected) => resync(reconnected),
      ),
    [client],
  );
}

/**
 * Melanggani `topic` selama halaman terbuka (FE §10.2–§10.4). `snapshot` memuat ulang data topik
 * itu lewat REST dan gagal (reject) bila tidak termuat; `onEvent` menerapkan event ke data itu, atau
 * mengembalikan `"reload"` bila isinya tidak cukup. Snapshot itu dibatasi satu per 10 detik.
 *
 * `disconnected` bernilai `true` selama realtime terputus dan data dimuat ulang tiap 10 detik.
 * `reload` meminta snapshot sekarang, setelah tindakan pengguna yang hasilnya tidak dikirim sebagai
 * event; event yang tiba selama snapshot itu dimuat tidak hilang.
 */
export function useTopic(
  topic: string,
  snapshot: () => Promise<unknown>,
  onEvent: (event: ServerEvent) => Applied,
): { disconnected: boolean; reload: () => void } {
  const client = use(RealtimeContext);
  const [disconnected, setDisconnected] = useState(false);
  const sync = useRef<TopicSyncHandle | null>(null);
  const load = useEffectEvent(snapshot);
  const apply = useEffectEvent((event: unknown) => onEvent(event as ServerEvent));
  useEffect(() => {
    const handle = syncTopic(client, topic, {
      snapshot: () => load(),
      onEvent: (event) => apply(event),
      onDegraded: setDisconnected,
    });
    sync.current = handle;
    return () => handle.stop();
  }, [client, topic]);
  const reload = useCallback(() => sync.current?.reload(), []);
  return { disconnected, reload };
}

/** Topik layar pengawas satu ujian (BE §11.3). */
export function examStaffTopic(examId: string): string {
  return `exam:${examId}:staff`;
}
