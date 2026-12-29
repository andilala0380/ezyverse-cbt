import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  backoffDelay,
  CLOSE_QUEUE_FULL,
  HEARTBEAT_MS,
  type ClientFrame,
  type ServerMessage,
  type WsCodec,
  WsClient,
} from "./ws-client";

/** Codec uji: format kabel sebenarnya menunggu Q-044. */
const codec: WsCodec = {
  encode: (frame) => JSON.stringify(frame),
  decode: (raw) => JSON.parse(raw) as ServerMessage,
};

class FakeSocket {
  readyState = 0;
  sent: ClientFrame[] = [];
  onopen: ((ev: Event) => void) | null = null;
  onclose: ((ev: CloseEvent) => void) | null = null;
  onmessage: ((ev: MessageEvent) => void) | null = null;
  constructor(readonly url: string) {}
  send(data: string) {
    this.sent.push(JSON.parse(data) as ClientFrame);
  }
  close() {
    this.readyState = 3;
  }
  open() {
    this.readyState = 1;
    this.onopen?.(new Event("open"));
  }
  receive(msg: ServerMessage) {
    this.onmessage?.(new MessageEvent("message", { data: JSON.stringify(msg) }));
  }
  drop(code = 1006) {
    this.readyState = 3;
    this.onclose?.(new CloseEvent("close", { code }));
  }
}

function setup(random = () => 1) {
  const sockets: FakeSocket[] = [];
  const events: [string, unknown][] = [];
  const snapshots: string[] = [];
  let tickets = 0;
  const client = new WsClient({
    codec,
    connectUrl: async () => `wss://sekolah.test/ws?ticket=t${++tickets}`,
    onEvent: (topic, event) => events.push([topic, event]),
    onSnapshot: (topic) => snapshots.push(topic),
    createSocket: (url) => {
      const socket = new FakeSocket(url);
      sockets.push(socket);
      return socket;
    },
    random,
  });
  const last = () => {
    const socket = sockets.at(-1);
    if (!socket) throw new Error("belum ada socket");
    return socket;
  };
  return { client, sockets, events, snapshots, last };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("backoffDelay", () => {
  it("1, 2, 4, 8, 16, lalu maks. 30 detik; jitter tidak melewati batas", () => {
    expect([0, 1, 2, 3, 4, 5, 9].map((n) => backoffDelay(n, () => 1))).toEqual([
      1000, 2000, 4000, 8000, 16000, 30000, 30000,
    ]);
    expect(backoffDelay(5, () => 0)).toBe(24000);
  });
});

describe("WsClient", () => {
  it("tiket baru tiap koneksi, ping saat tersambung, lalu tiap 15 detik", async () => {
    const { client, last } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(last().url).toBe("wss://sekolah.test/ws?ticket=t1");
    last().open();
    expect(last().sent).toEqual([{ kind: "ping" }]);
    await vi.advanceTimersByTimeAsync(HEARTBEAT_MS * 2);
    expect(last().sent).toEqual([{ kind: "ping" }, { kind: "ping" }, { kind: "ping" }]);
    client.stop();
  });

  it("seq melompat memicu snapshot topik itu", async () => {
    const { client, last, events, snapshots } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    const topic = "exam:e1:staff";
    last().receive({ kind: "event", topic, seq: 10, event: "a" });
    last().receive({ kind: "event", topic, seq: 11, event: "b" });
    expect(snapshots).toEqual([]);
    last().receive({ kind: "event", topic, seq: 14, event: "c" });
    expect(snapshots).toEqual([topic]);
    expect(events.map(([, e]) => e)).toEqual(["a", "b", "c"]);
    client.stop();
  });

  it("seq null diteruskan tanpa mengganggu urutan seq", async () => {
    const { client, last, events, snapshots } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    const topic = "exam:e1:staff";
    last().receive({ kind: "event", topic, seq: 10, event: "a" });
    last().receive({ kind: "event", topic, seq: null, event: "progres" });
    last().receive({ kind: "event", topic, seq: 11, event: "b" });
    expect(snapshots).toEqual([]);
    expect(events.map(([, e]) => e)).toEqual(["a", "progres", "b"]);
    client.stop();
  });

  it("putus: reconnect dengan backoff, kirim ulang langganan, lalu snapshot", async () => {
    const { client, sockets, last, snapshots } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    client.subscribe("exam:e1:staff");
    last().drop();
    await vi.advanceTimersByTimeAsync(999);
    expect(sockets).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(sockets).toHaveLength(2);
    last().drop();
    await vi.advanceTimersByTimeAsync(1999);
    expect(sockets).toHaveLength(2);
    await vi.advanceTimersByTimeAsync(1);
    expect(sockets).toHaveLength(3);
    last().open();
    expect(last().sent).toContainEqual({ kind: "subscribe", topic: "exam:e1:staff" });
    expect(snapshots).toEqual(["exam:e1:staff"]);
    client.stop();
  });

  it("kode 4008: langsung sambung ulang lalu snapshot", async () => {
    const { client, sockets, last, snapshots } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    client.subscribe("exam:e1:staff");
    last().drop(CLOSE_QUEUE_FULL);
    await vi.advanceTimersByTimeAsync(0);
    expect(sockets).toHaveLength(2);
    last().open();
    expect(snapshots).toEqual(["exam:e1:staff"]);
    client.stop();
  });

  it("reconnect_hint: tutup lalu sambung ulang dalam 0–10 detik", async () => {
    const { client, sockets, last } = setup(() => 0.5);
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    last().receive({ kind: "reconnect_hint" });
    expect(sockets[0]?.readyState).toBe(3);
    await vi.advanceTimersByTimeAsync(4999);
    expect(sockets).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(sockets).toHaveLength(2);
    client.stop();
  });

  it("stop menghentikan reconnect", async () => {
    const { client, sockets, last } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    client.stop();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(sockets).toHaveLength(1);
  });
});
