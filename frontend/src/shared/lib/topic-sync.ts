// Menjaga data satu topik realtime tetap sesuai dengan server (FE §10.3, §10.4; PRD 7.4): snapshot
// REST saat langganan aktif atau `seq` melompat, dan polling saat realtime terputus terlalu lama.
import type { WsClient } from "@/shared/lib/ws-client";

/** Selama ini tanpa realtime sebelum beralih ke polling. */
export const DEGRADED_AFTER_MS = 30_000;
/** Jeda antar snapshot selama polling. */
export const POLL_MS = 10_000;
/** Jeda terpendek antar snapshot yang diminta event. */
export const RELOAD_MS = 10_000;

/** `"reload"`: isi event tidak cukup, data perlu dimuat ulang. */
export type Applied = "reload" | undefined;

export type TopicSync = {
  /** Memuat ulang data topik; gagal (reject) bila tidak termuat. */
  snapshot: () => Promise<unknown>;
  onEvent: (event: unknown) => Applied;
  /** `true` saat beralih ke polling, `false` saat realtime pulih. */
  onDegraded: (degraded: boolean) => void;
};

export type TopicSyncHandle = {
  stop: () => void;
  /** Snapshot sekarang juga, tanpa menunggu jeda, misalnya setelah tindakan pengguna sendiri. */
  reload: () => void;
};

/**
 * `client` null (tanpa sambungan realtime) berakhir di polling.
 *
 * Data dianggap segar bila langganannya aktif dan snapshot sesudahnya berhasil. Snapshot yang gagal
 * karena itu juga berujung pada polling, yang mengulanginya.
 */
export function syncTopic(
  client: WsClient | null,
  topic: string,
  sync: TopicSync,
): TopicSyncHandle {
  let live = false;
  let synced = false;
  let stopped = false;
  /** Snapshot yang sedang dimuat; hasil snapshot yang lebih lama diabaikan. */
  let loading: object | null = null;
  /** Event yang tiba selama snapshot dimuat; tanpa ditahan, snapshot menimpanya dengan data lama. */
  let held: unknown[] = [];
  let grace: ReturnType<typeof setTimeout> | null = null;
  let poll: ReturnType<typeof setInterval> | null = null;
  /** Berjalan selama {@link RELOAD_MS} sejak snapshot terakhir dimulai. */
  let cooldown: ReturnType<typeof setTimeout> | null = null;
  let wanted = false;

  const update = () => {
    if (stopped) return;
    if (live && synced) {
      if (grace) clearTimeout(grace);
      grace = null;
      if (poll) {
        clearInterval(poll);
        poll = null;
        sync.onDegraded(false);
      }
    } else if (!grace && !poll) {
      grace = setTimeout(() => {
        grace = null;
        poll = setInterval(tick, POLL_MS);
        sync.onDegraded(true);
        tick();
      }, DEGRADED_AFTER_MS);
    }
  };

  const load = async () => {
    const current = {};
    loading = current;
    wanted = false;
    if (cooldown) clearTimeout(cooldown);
    cooldown = setTimeout(() => {
      cooldown = null;
      if (wanted) void load();
    }, RELOAD_MS);
    const loaded = await sync.snapshot().then(
      () => true,
      () => false,
    );
    if (stopped || loading !== current) return;
    loading = null;
    synced = loaded;
    const events = held;
    held = [];
    for (const event of events) apply(event);
    update();
  };

  /** Banyak event berdekatan (siswa mulai bersamaan) berbagi satu snapshot. */
  const apply = (event: unknown) => {
    if (sync.onEvent(event) !== "reload") return;
    if (cooldown) wanted = true;
    else void load();
  };

  const tick = () => {
    client?.retry(topic);
    // Server lambat: menunggu snapshot yang berjalan, bukan mengulanginya dari awal.
    if (!loading) void load();
  };

  const unsubscribe = client?.subscribe(topic, {
    onEvent: (event) => {
      if (loading) held.push(event);
      else apply(event);
    },
    onLive: (value) => {
      // Setelah tersambung lagi, data baru segar setelah snapshot berikutnya.
      live = value;
      synced = false;
      update();
    },
    onSnapshot: () => {
      synced = false;
      void load();
      update();
    },
  });
  update();

  return {
    stop: () => {
      stopped = true;
      if (grace) clearTimeout(grace);
      if (cooldown) clearTimeout(cooldown);
      if (poll) {
        clearInterval(poll);
        sync.onDegraded(false);
      }
      unsubscribe?.();
    },
    reload: () => void load(),
  };
}
