import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakeSocket } from "../../test/fake-socket";

import {
  backoffDelay,
  CLOSE_QUEUE_FULL,
  HEARTBEAT_MS,
  type ServerMessage,
  type WsCodec,
  WsClient,
} from "./ws-client";

/** Codec uji: pesan dikirim apa adanya; format kabel diuji di `realtime.test.ts`. */
const codec: WsCodec = {
  encode: (frame) => JSON.stringify(frame),
  decode: (raw) => JSON.parse(raw) as ServerMessage,
};

function setup(random = () => 1) {
  const sockets: FakeSocket[] = [];
  const log: unknown[] = [];
  let tickets = 0;
  const client = new WsClient({
    codec,
    connectUrl: async () => `wss://sekolah.test/ws?ticket=t${++tickets}`,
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
  /** Penerima yang mencatat semua panggilannya di `log`. */
  const sink = {
    onEvent: (event: unknown) => log.push(event),
    onLive: (live: boolean) => log.push(live ? "live" : "mati"),
    onSnapshot: () => log.push("snapshot"),
  };
  return { client, sockets, log, sink, last };
}

const TOPIC = "exam:e1:staff";
const subscribe = { kind: "subscribe", topic: TOPIC };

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
    expect(last().frames()).toEqual([{ kind: "ping" }]);
    await vi.advanceTimersByTimeAsync(HEARTBEAT_MS * 2);
    expect(last().frames()).toEqual([{ kind: "ping" }, { kind: "ping" }, { kind: "ping" }]);
    client.stop();
  });

  it("langganan aktif: snapshot sekali; seq melompat: snapshot lagi; seq null diabaikan", async () => {
    const { client, last, log, sink } = setup();
    client.start();
    client.subscribe(TOPIC, sink);
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    expect(last().frames()).toEqual([{ kind: "ping" }, subscribe]);
    expect(log).toEqual([]);
    last().receive({ kind: "subscribed", topic: TOPIC });
    expect(log.splice(0)).toEqual(["live", "snapshot"]);
    last().receive({ kind: "event", topic: TOPIC, seq: 10, event: "a" });
    last().receive({ kind: "event", topic: TOPIC, seq: null, event: "progres" });
    last().receive({ kind: "event", topic: TOPIC, seq: 11, event: "b" });
    expect(log.splice(0)).toEqual(["a", "progres", "b"]);
    last().receive({ kind: "event", topic: TOPIC, seq: 14, event: "c" });
    expect(log).toEqual(["snapshot", "c"]);
    client.stop();
  });

  it("listen menerima event semua topik; topik lain tidak sampai ke penerima", async () => {
    const { client, last, log, sink } = setup();
    const heard: unknown[] = [];
    const stop = client.listen((event) => heard.push(event));
    client.subscribe(TOPIC, sink);
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    last().receive({ kind: "event", topic: "staff", seq: 1, event: "a" });
    last().receive({ kind: "event", topic: "staff", seq: 5, event: "b" });
    last().receive({ kind: "event", topic: TOPIC, seq: 1, event: "c" });
    expect(heard).toEqual(["a", "b", "c"]);
    expect(log).toEqual(["c"]);
    stop();
    last().receive({ kind: "event", topic: "staff", seq: 6, event: "d" });
    expect(heard).toHaveLength(3);
    client.stop();
  });

  it("listen diberi tahu saat event mungkin terlewat: tersambung dan seq melompat (FE §10.3)", async () => {
    const { client, last, sink } = setup();
    const resyncs: boolean[] = [];
    const stop = client.listen(
      () => undefined,
      (reconnected) => resyncs.push(reconnected),
    );
    client.subscribe(TOPIC, sink);
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    expect(resyncs.splice(0)).toEqual([false]);
    last().receive({ kind: "event", topic: "user:u1", seq: 1, event: "a" });
    last().receive({ kind: "event", topic: "user:u1", seq: 2, event: "b" });
    expect(resyncs).toEqual([]);
    last().receive({ kind: "event", topic: "user:u1", seq: 4, event: "c" });
    expect(resyncs.splice(0)).toEqual([true]);
    // Topik yang dilanggani punya snapshot sendiri.
    last().receive({ kind: "event", topic: TOPIC, seq: 1, event: "d" });
    last().receive({ kind: "event", topic: TOPIC, seq: 5, event: "e" });
    expect(resyncs).toEqual([]);
    last().drop();
    await vi.advanceTimersByTimeAsync(1_000);
    last().open();
    expect(resyncs.splice(0)).toEqual([true]);
    stop();
    client.stop();
  });

  it("putus: reconnect dengan backoff, langganan dikirim ulang, snapshot setelah aktif", async () => {
    const { client, sockets, last, log, sink } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    client.subscribe(TOPIC, sink);
    last().receive({ kind: "subscribed", topic: TOPIC });
    last().receive({ kind: "event", topic: TOPIC, seq: 10, event: "a" });
    log.length = 0;
    last().drop();
    expect(log.splice(0)).toEqual(["mati"]);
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
    expect(last().frames()).toContainEqual(subscribe);
    expect(log).toEqual([]);
    last().receive({ kind: "subscribed", topic: TOPIC });
    // Urutan seq dimulai lagi: snapshot dari `subscribed` sudah mencakup celahnya.
    last().receive({ kind: "event", topic: TOPIC, seq: 20, event: "b" });
    expect(log).toEqual(["live", "snapshot", "b"]);
    client.stop();
  });

  it("kode 4008: langsung sambung ulang", async () => {
    const { client, sockets, last } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    last().drop(CLOSE_QUEUE_FULL);
    await vi.advanceTimersByTimeAsync(0);
    expect(sockets).toHaveLength(2);
    client.stop();
  });

  it("izin dicabut: snapshot sekali; retry hanya mengirim langganan yang belum aktif", async () => {
    const { client, last, log, sink } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    client.subscribe(TOPIC, sink);
    last().receive({ kind: "rejected", topic: TOPIC });
    expect(log).toEqual([]);
    client.retry(TOPIC);
    last().receive({ kind: "subscribed", topic: TOPIC });
    client.retry(TOPIC);
    expect(last().frames()).toEqual([{ kind: "ping" }, subscribe, subscribe]);
    log.length = 0;
    last().receive({ kind: "rejected", topic: TOPIC });
    last().receive({ kind: "rejected", topic: TOPIC });
    expect(log).toEqual(["mati", "snapshot"]);
    client.stop();
  });

  it("berhenti berlangganan: server diberi tahu dan penerima tidak dipanggil lagi", async () => {
    const { client, last, log, sink } = setup();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    last().open();
    const leave = client.subscribe(TOPIC, sink);
    const next = { ...sink };
    client.subscribe(TOPIC, next);
    // Penerima lama tidak melepas langganan penerima penggantinya.
    leave();
    expect(last().frames()).toEqual([{ kind: "ping" }, subscribe, subscribe]);
    client.subscribe(TOPIC, sink)();
    expect(last().frames().at(-1)).toEqual({ kind: "unsubscribe", topic: TOPIC });
    last().receive({ kind: "subscribed", topic: TOPIC });
    last().receive({ kind: "event", topic: TOPIC, seq: 1, event: "a" });
    client.retry(TOPIC);
    expect(last().frames()).toHaveLength(5);
    expect(log).toEqual([]);
    client.stop();
  });

  it("stop lalu start selagi tiket diminta hanya membuka satu soket", async () => {
    const { client, sockets } = setup();
    client.start();
    client.stop();
    client.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(sockets).toHaveLength(1);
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
