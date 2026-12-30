// Klien realtime (FE §10). Mengurus koneksi, heartbeat, reconnect, langganan topik, dan urutan `seq`
// per topik. Format kabel (Q-044) ada di `codec` pemanggil.

export type ClientFrame =
  { kind: "ping" } | { kind: "subscribe"; topic: string } | { kind: "unsubscribe"; topic: string };

export type ServerMessage =
  /** `seq` null: event di luar urutan kanal (`progress_batch`, ADR-0026). */
  | { kind: "event"; topic: string; seq: number | null; event: unknown }
  /** Langganan topik ini aktif di server (Q-159). */
  | { kind: "subscribed"; topic: string }
  /** Langganan topik ini ditolak atau dicabut (Q-088, Q-159). */
  | { kind: "rejected"; topic: string }
  | { kind: "reconnect_hint" };

export type WsCodec = {
  encode: (frame: ClientFrame) => string;
  /** `null` = pesan tidak dikenal, diabaikan. */
  decode: (raw: string) => ServerMessage | null;
};

type SocketLike = {
  readyState: number;
  send: (data: string) => void;
  close: (code?: number) => void;
  onopen: ((ev: Event) => void) | null;
  onclose: ((ev: CloseEvent) => void) | null;
  onmessage: ((ev: MessageEvent) => void) | null;
};

/** Penerima satu topik yang dilanggani klien. */
export type TopicSink = {
  onEvent: (event: unknown) => void;
  /** Event topik ini sampai (`true`) atau tidak lagi sampai (`false`) ke klien. */
  onLive: (live: boolean) => void;
  /**
   * Ambil snapshot REST topik ini (FE §10.3): langganannya baru aktif, juga setelah reconnect;
   * `seq` melompat; atau langganannya dicabut.
   */
  onSnapshot: () => void;
};

/** Penerima semua event, termasuk dari kanal yang diikutkan server. */
type Listener = {
  onEvent: (event: unknown) => void;
  /**
   * Event kanal yang diikutkan server mungkin terlewat: koneksi terbuka (`reconnected` bernilai
   * `false` untuk yang pertama) atau `seq` melompat (FE §10.3).
   */
  onResync?: (reconnected: boolean) => void;
};

export type WsClientOptions = {
  codec: WsCodec;
  /** `POST /api/v1/ws/ticket` lalu URL `wss://<host>/ws?ticket=…` (FE §10.1 langkah 1–2). */
  connectUrl: () => Promise<string>;
  createSocket?: (url: string) => SocketLike;
  random?: () => number;
};

export const HEARTBEAT_MS = 15_000;
export const BACKOFF_STEPS_MS = [1_000, 2_000, 4_000, 8_000, 16_000, 30_000] as const;
export const RECONNECT_HINT_MAX_MS = 10_000;
export const CLOSE_QUEUE_FULL = 4008;
const OPEN = 1;

/** Jeda reconnect ke-`attempt` (0-based): 1, 2, 4, 8, 16, maks. 30 detik; jitter memotong hingga 20%. */
export function backoffDelay(attempt: number, random: () => number = Math.random): number {
  const base = BACKOFF_STEPS_MS[Math.min(attempt, BACKOFF_STEPS_MS.length - 1)] ?? 30_000;
  return Math.round(base * (0.8 + 0.2 * random()));
}

export class WsClient {
  private readonly opts: WsClientOptions;
  private readonly random: () => number;
  private socket: SocketLike | null = null;
  private heartbeat: ReturnType<typeof setInterval> | null = null;
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private attempt = 0;
  private stopped = true;
  /** Naik setiap `start`; tiket yang diminta sebelum `stop` tidak lagi dipakai. */
  private run = 0;
  private readonly lastSeq = new Map<string, number>();
  /** Sudah pernah tersambung sejak `start`. */
  private opened = false;
  private readonly listeners = new Set<Listener>();
  private readonly subscriptions = new Map<string, TopicSink>();
  private readonly live = new Set<string>();

  constructor(opts: WsClientOptions) {
    this.opts = opts;
    this.random = opts.random ?? Math.random;
  }

  start(): void {
    if (!this.stopped) return;
    this.stopped = false;
    this.attempt = 0;
    this.opened = false;
    this.run += 1;
    void this.connect();
  }

  stop(): void {
    this.stopped = true;
    this.detach()?.close();
  }

  /** Mengembalikan fungsi berhenti. */
  listen(onEvent: Listener["onEvent"], onResync?: Listener["onResync"]): () => void {
    const listener = { onEvent, onResync };
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /**
   * Melanggani topik staf (FE §10.2) dengan satu penerima; dikirim ulang setelah reconnect.
   * Mengembalikan fungsi berhenti berlangganan.
   */
  subscribe(topic: string, sink: TopicSink): () => void {
    this.subscriptions.set(topic, sink);
    this.lastSeq.delete(topic);
    this.live.delete(topic);
    this.send({ kind: "subscribe", topic });
    return () => {
      if (this.subscriptions.get(topic) !== sink) return;
      this.subscriptions.delete(topic);
      this.live.delete(topic);
      this.send({ kind: "unsubscribe", topic });
    };
  }

  /** Mencoba lagi langganan yang belum aktif, misalnya setelah ditolak karena galat sesaat. */
  retry(topic: string): void {
    if (this.subscriptions.has(topic) && !this.live.has(topic)) {
      this.send({ kind: "subscribe", topic });
    }
  }

  private send(frame: ClientFrame): void {
    if (this.socket?.readyState === OPEN) this.socket.send(this.opts.codec.encode(frame));
  }

  private async connect(): Promise<void> {
    const run = this.run;
    const url = await this.opts.connectUrl().catch(() => null);
    if (this.stopped || run !== this.run) return;
    if (url === null) {
      this.scheduleReconnect(backoffDelay(this.attempt++, this.random));
      return;
    }
    const create = this.opts.createSocket ?? ((u: string) => new WebSocket(u));
    const socket = create(url);
    this.socket = socket;
    socket.onopen = () => this.handleOpen();
    socket.onmessage = (ev) => this.handleMessage(String(ev.data));
    socket.onclose = (ev) => this.handleClose(socket, ev.code);
  }

  private handleOpen(): void {
    this.attempt = 0;
    // Ping pertama langsung saat tersambung agar presence tercatat tanpa menunggu 15 detik; aturan
    // satu perangkat (PRD AUTH-03) memakai presence itu.
    this.send({ kind: "ping" });
    this.heartbeat = setInterval(() => this.send({ kind: "ping" }), HEARTBEAT_MS);
    this.lastSeq.clear();
    for (const topic of this.subscriptions.keys()) this.send({ kind: "subscribe", topic });
    const reconnected = this.opened;
    this.opened = true;
    this.resync(reconnected);
  }

  private resync(reconnected: boolean): void {
    for (const listener of this.listeners) listener.onResync?.(reconnected);
  }

  private handleMessage(raw: string): void {
    const msg = this.opts.codec.decode(raw);
    if (!msg) return;
    if (msg.kind === "reconnect_hint") {
      this.detach()?.close();
      this.scheduleReconnect(Math.round(this.random() * RECONNECT_HINT_MAX_MS));
      return;
    }
    const sink = this.subscriptions.get(msg.topic);
    if (msg.kind === "subscribed") {
      if (!sink) return;
      // Snapshot sesudah langganan aktif, agar event di antara keduanya tidak hilang (Q-159).
      this.live.add(msg.topic);
      sink.onLive(true);
      sink.onSnapshot();
      return;
    }
    if (msg.kind === "rejected") {
      // Izin dicabut: snapshot memberi tahu halaman lewat 403. Penolakan pertama tidak perlu,
      // karena halaman sudah memuat datanya sendiri.
      if (!this.live.delete(msg.topic)) return;
      sink?.onLive(false);
      sink?.onSnapshot();
      return;
    }
    if (msg.seq !== null) {
      const last = this.lastSeq.get(msg.topic);
      this.lastSeq.set(msg.topic, msg.seq);
      if (last !== undefined && msg.seq !== last + 1) {
        if (sink) sink.onSnapshot();
        else this.resync(true);
      }
    }
    sink?.onEvent(msg.event);
    for (const listener of this.listeners) listener.onEvent(msg.event);
  }

  private handleClose(socket: SocketLike, code: number): void {
    if (socket !== this.socket) return;
    this.detach();
    // 4008 (antrean penuh): langsung sambung ulang lalu snapshot (FE §10.1 langkah 5).
    const delay = code === CLOSE_QUEUE_FULL ? 0 : backoffDelay(this.attempt++, this.random);
    this.scheduleReconnect(delay);
  }

  /** Melepas soket dan timer; semua langganan berhenti sampai tersambung lagi. */
  private detach(): SocketLike | null {
    const socket = this.socket;
    this.socket = null;
    if (this.heartbeat) clearInterval(this.heartbeat);
    if (this.reconnectTimer) clearTimeout(this.reconnectTimer);
    this.heartbeat = null;
    this.reconnectTimer = null;
    const lost = [...this.live];
    this.live.clear();
    for (const topic of lost) this.subscriptions.get(topic)?.onLive(false);
    return socket;
  }

  private scheduleReconnect(delay: number): void {
    if (this.stopped) return;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      void this.connect();
    }, delay);
  }
}
