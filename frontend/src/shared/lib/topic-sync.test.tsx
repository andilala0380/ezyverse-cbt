import { act, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FakeSocket } from "../../test/fake-socket";

import { examStaffTopic, RealtimeContext, type ServerEvent, useTopic, wsCodec } from "./realtime";
import { DEGRADED_AFTER_MS, POLL_MS, RELOAD_MS } from "./topic-sync";
import { WsClient } from "./ws-client";

const EXAM = "e1";
const TOPIC = examStaffTopic(EXAM);

/** Halaman uji: server menyimpan daftar kejadian; snapshot memuatnya, event menambahkannya. */
function setup() {
  const sockets: FakeSocket[] = [];
  const state = {
    /** Selama `false`, tiket gagal diterbitkan (Dragonfly mati). */
    online: true,
    snapshots: 0,
    fail: false,
    /** Lama REST menjawab. */
    delay: 0,
    server: [] as string[],
    shown: [] as string[],
  };
  const client = new WsClient({
    codec: wsCodec,
    connectUrl: async () => {
      if (!state.online) throw new Error("tiket gagal");
      return "wss://sekolah.test/ws?ticket=t";
    },
    createSocket: (url) => {
      const socket = new FakeSocket(url);
      sockets.push(socket);
      return socket;
    },
    random: () => 1,
  });
  const snapshot = async () => {
    state.snapshots += 1;
    const [data, fail] = [[...state.server], state.fail];
    if (state.delay > 0) await new Promise((done) => setTimeout(done, state.delay));
    if (fail) throw new Error("gagal dimuat");
    state.shown = data;
  };
  const onEvent = (event: ServerEvent) => {
    state.shown.push(event.type);
    return event.type === "started" ? "reload" : undefined;
  };
  function Page({ topic }: { topic: string }) {
    const { disconnected, reload } = useTopic(topic, snapshot, onEvent);
    return <button onClick={reload}>{disconnected ? "polling" : "realtime"}</button>;
  }
  const tree = (topic: string | null, shared: WsClient | null = client) => (
    <RealtimeContext value={shared}>{topic ? <Page topic={topic} /> : null}</RealtimeContext>
  );
  const last = () => {
    const socket = sockets.at(-1);
    if (!socket) throw new Error("belum ada soket");
    return socket;
  };
  const event = (seq: number, type: string) =>
    last().receive({ type, topic: TOPIC, seq, data: {} });
  const subscribed = () => last().receive({ type: "subscribed", topic: TOPIC, data: {} });
  /** Soket terbaru tersambung dan langganannya aktif. */
  const connect = async () => {
    await act(async () => {
      last().open();
      subscribed();
      await vi.advanceTimersByTimeAsync(0);
    });
  };
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  return { client, state, sockets, last, tree, event, subscribed, connect, wait };
}

const mode = () => screen.getByText(/polling|realtime/).textContent;

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("useTopic (FE §10.2–§10.4)", () => {
  it("terputus lebih dari 30 detik: polling tiap 10 detik, lalu realtime lagi saat pulih", async () => {
    const t = setup();
    t.client.start();
    render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    expect(t.state.snapshots).toBe(1);
    await t.wait(5 * 60_000);
    expect([mode(), t.state.snapshots]).toEqual(["realtime", 1]);

    t.state.online = false;
    act(() => t.last().drop(1000));
    await t.wait(DEGRADED_AFTER_MS - 1);
    expect([mode(), t.state.snapshots]).toEqual(["realtime", 1]);
    await t.wait(1);
    expect([mode(), t.state.snapshots]).toEqual(["polling", 2]);
    await t.wait(POLL_MS * 3);
    expect([mode(), t.state.snapshots]).toEqual(["polling", 5]);

    // Pulih pada percobaan sambung berikutnya (jeda terlama 30 detik).
    t.state.online = true;
    await t.wait(30_000);
    expect(t.sockets).toHaveLength(2);
    const before = t.state.snapshots;
    await t.connect();
    expect([mode(), t.state.snapshots]).toEqual(["realtime", before + 1]);
    await t.wait(5 * 60_000);
    expect(t.state.snapshots).toBe(before + 1);
    t.client.stop();
  });

  it("putus sebentar: snapshot setelah tersambung lagi, tanpa polling", async () => {
    const t = setup();
    t.client.start();
    render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    t.state.server = ["violation"];
    act(() => t.last().drop(1000));
    await t.wait(1_000);
    await t.connect();
    expect(t.state.shown).toEqual(["violation"]);
    await t.wait(DEGRADED_AFTER_MS + POLL_MS);
    expect([mode(), t.state.snapshots]).toEqual(["realtime", 2]);
    t.client.stop();
  });

  it("seq melompat: event yang tiba selama snapshot dimuat tidak tertimpa", async () => {
    const t = setup();
    t.client.start();
    render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    act(() => t.event(1, "a"));
    t.state.server = ["a", "b", "c"];
    t.state.delay = 500;
    act(() => t.event(3, "c-event"));
    await t.wait(100);
    act(() => t.event(4, "d"));
    expect(t.state.shown).toEqual(["a"]);
    await t.wait(400);
    expect(t.state.shown).toEqual(["a", "b", "c", "c-event", "d"]);
    act(() => t.event(5, "e"));
    expect(t.state.shown.at(-1)).toBe("e");
    t.client.stop();
  });

  it("event yang meminta muat ulang berbagi satu snapshot per 10 detik", async () => {
    const t = setup();
    t.client.start();
    render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    // Lama setelah snapshot terakhir: langsung dimuat.
    await t.wait(60_000);
    t.state.server = ["pertama"];
    await act(async () => {
      t.event(1, "started");
      await vi.advanceTimersByTimeAsync(0);
    });
    expect([t.state.snapshots, t.state.shown]).toEqual([2, ["pertama"]]);

    // Banyak siswa mulai bersamaan: satu snapshot setelah jedanya habis, lalu berhenti.
    t.state.server = ["semua"];
    act(() => {
      for (let seq = 2; seq <= 200; seq++) t.event(seq, "started");
    });
    await t.wait(RELOAD_MS - 1);
    expect(t.state.snapshots).toBe(2);
    await t.wait(1);
    expect([t.state.snapshots, t.state.shown]).toEqual([3, ["semua"]]);
    await t.wait(5 * 60_000);
    expect([mode(), t.state.snapshots]).toEqual(["realtime", 3]);
    t.client.stop();
  });

  it("snapshot gagal: polling mengulanginya sampai berhasil", async () => {
    const t = setup();
    t.state.fail = true;
    t.client.start();
    render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    await t.wait(DEGRADED_AFTER_MS);
    expect(mode()).toBe("polling");
    t.state.fail = false;
    await t.wait(POLL_MS);
    expect(mode()).toBe("realtime");
    t.client.stop();
  });

  it("server lambat: polling menunggu snapshot yang berjalan", async () => {
    const t = setup();
    t.state.delay = 25_000;
    render(t.tree(TOPIC, null));
    await t.wait(DEGRADED_AFTER_MS + 24_999);
    expect(t.state.snapshots).toBe(1);
    await t.wait(POLL_MS);
    expect(t.state.snapshots).toBe(2);
  });

  it("langganan ditolak sesaat dicoba lagi bersama polling", async () => {
    const t = setup();
    t.client.start();
    render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    await act(async () => {
      t.last().receive({ type: "error", topic: TOPIC, data: { code: "forbidden" } });
      await vi.advanceTimersByTimeAsync(0);
    });
    // Halaman mendengar 403 dari snapshot ini bila izinnya memang dicabut.
    expect(t.state.snapshots).toBe(2);
    await t.wait(DEGRADED_AFTER_MS);
    expect(mode()).toBe("polling");
    const subscribe = JSON.stringify({ type: "subscribe", topic: TOPIC });
    expect(t.last().sent.filter((frame) => frame === subscribe)).toHaveLength(2);
    await act(async () => {
      t.subscribed();
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(mode()).toBe("realtime");
    t.client.stop();
  });

  it("tanpa sambungan realtime (impersonasi) berakhir di polling", async () => {
    const t = setup();
    render(t.tree(TOPIC, null));
    await t.wait(DEGRADED_AFTER_MS);
    expect([mode(), t.state.snapshots]).toEqual(["polling", 1]);
  });

  it("muat ulang yang diminta pengguna tidak menunggu jeda dan tidak menghilangkan event", async () => {
    const t = setup();
    t.client.start();
    render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    expect(t.state.snapshots).toBe(1);
    t.state.delay = 100;
    act(() => screen.getByRole("button").click());
    expect(t.state.snapshots).toBe(2);
    await act(async () => t.event(1, "mulai"));
    await t.wait(100);
    expect(t.state.shown).toEqual(["mulai"]);
    t.client.stop();
  });

  it("pindah ujian mengganti langganan; keluar halaman menghentikan semuanya", async () => {
    const t = setup();
    t.client.start();
    const page = render(t.tree(TOPIC));
    await t.wait(0);
    await t.connect();
    const other = examStaffTopic("e2");
    page.rerender(t.tree(other));
    expect(t.last().frames().slice(-2)).toEqual([
      { type: "unsubscribe", topic: TOPIC },
      { type: "subscribe", topic: other },
    ]);
    await t.wait(DEGRADED_AFTER_MS);
    expect(mode()).toBe("polling");
    page.rerender(t.tree(null));
    expect(t.last().frames().at(-1)).toEqual({ type: "unsubscribe", topic: other });
    const before = t.state.snapshots;
    await t.wait(5 * 60_000);
    expect(t.state.snapshots).toBe(before);
    t.client.stop();
  });
});
