// Klien realtime (FE §10). Mengurus koneksi, heartbeat, reconnect, dan urutan `seq` per topik.
// Format kabel frame klien dan `reconnect_hint` belum ditetapkan (Q-044), jadi pemanggil memberi
// `codec`; klien ini tidak mengarang bentuk JSON.

export type ClientFrame =
  { kind: "ping" } | { kind: "subscribe"; topic: string } | { kind: "unsubscribe"; topic: string };

export type ServerMessage =
  /** `seq` null: event di luar urutan kanal (`progress_batch`, ADR-0026). */
  { kind: "event"; topic: string; seq: number | null; event: unknown } | { kind: "reconnect_hint" };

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

export type WsClientOptions = {
  codec: WsCodec;
  /** `POST /api/v1/ws/ticket` lalu URL `wss://<host>/ws?ticket=…` (FE §10.1 langkah 1–2). */
  connectUrl: () => Promise<string>;
  onEvent: (topic: string, event: unknown) => void;
  /** Ambil snapshot REST topik ini: `seq` melompat, atau setelah reconnect (FE §10.3). */
  onSnapshot: (topic: string) => void;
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
  private hadConnection = false;
  private readonly lastSeq = new Map<string, number>();
  private readonly subscriptions = new Set<string>();

  constructor(opts: WsClientOptions) {
    this.opts = opts;
    this.random = opts.random ?? Math.random;
  }

  start(): void {
    if (!this.stopped) return;
    this.stopped = false;
    void this.connect();
  }

  stop(): void {
    this.stopped = true;
    this.clearTimers();
    const socket = this.socket;
    this.socket = null;
    socket?.close();
  }

  /** Langganan topik staf (FE §10.2); dikirim ulang setelah reconnect. */
  subscribe(topic: string): void {
    this.subscriptions.add(topic);
    this.send({ kind: "subscribe", topic });
  }

  unsubscribe(topic: string): void {
    this.subscriptions.delete(topic);
    this.lastSeq.delete(topic);
    this.send({ kind: "unsubscribe", topic });
  }

  private send(frame: ClientFrame): void {
    if (this.socket?.readyState === OPEN) this.socket.send(this.opts.codec.encode(frame));
  }

  private async connect(): Promise<void> {
    let url: string;
    try {
      url = await this.opts.connectUrl();
    } catch {
      this.scheduleReconnect(backoffDelay(this.attempt++, this.random));
      return;
    }
    if (this.stopped) return;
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
    for (const topic of this.subscriptions) this.send({ kind: "subscribe", topic });
    if (this.hadConnection) {
      // Setelah reconnect selalu ambil snapshot topik yang sedang dibuka (FE §10.3).
      this.lastSeq.clear();
      for (const topic of this.subscriptions) this.opts.onSnapshot(topic);
    }
    this.hadConnection = true;
  }

  private handleMessage(raw: string): void {
    const msg = this.opts.codec.decode(raw);
    if (!msg) return;
    if (msg.kind === "reconnect_hint") {
      this.reconnectNow(Math.round(this.random() * RECONNECT_HINT_MAX_MS));
      return;
    }
    if (msg.seq !== null) {
      const last = this.lastSeq.get(msg.topic);
      this.lastSeq.set(msg.topic, msg.seq);
      if (last !== undefined && msg.seq !== last + 1) this.opts.onSnapshot(msg.topic);
    }
    this.opts.onEvent(msg.topic, msg.event);
  }

  private handleClose(socket: SocketLike, code: number): void {
    if (socket !== this.socket) return;
    this.socket = null;
    this.clearTimers();
    if (this.stopped) return;
    // 4008 (antrean penuh): langsung sambung ulang lalu snapshot (FE §10.1 langkah 5).
    const delay = code === CLOSE_QUEUE_FULL ? 0 : backoffDelay(this.attempt++, this.random);
    this.scheduleReconnect(delay);
  }

  private reconnectNow(delay: number): void {
    const socket = this.socket;
    this.socket = null;
    this.clearTimers();
    socket?.close();
    this.scheduleReconnect(delay);
  }

  private scheduleReconnect(delay: number): void {
    if (this.stopped) return;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      void this.connect();
    }, delay);
  }

  private clearTimers(): void {
    if (this.heartbeat) clearInterval(this.heartbeat);
    if (this.reconnectTimer) clearTimeout(this.reconnectTimer);
    this.heartbeat = null;
    this.reconnectTimer = null;
  }
}
