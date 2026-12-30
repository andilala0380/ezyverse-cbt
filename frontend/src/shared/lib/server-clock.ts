// Waktu server di klien (FE §11.2): `offset = server_now − Date.now()`, lalu `now() + offset`.
// Jam perangkat yang diubah tidak memengaruhi keputusan yang bergantung pada waktu.
import { useSyncExternalStore } from "react";

/** Selisih milidetik antara jam server (`server_now`) dan jam perangkat saat respons diterima. */
export function serverOffset(serverNow: string, deviceNow: number = Date.now()): number {
  const server = Date.parse(serverNow);
  return Number.isNaN(server) ? 0 : server - deviceNow;
}

/** Perkiraan waktu server sekarang (milidetik epoch). */
export function serverNow(offset: number, deviceNow: number = Date.now()): number {
  return deviceNow + offset;
}

/**
 * Jam server untuk halaman pengerjaan. Diukur dengan `performance.now()` yang tidak ikut berubah saat
 * jam perangkat diganti di tengah ujian, sehingga sisa waktu tidak melompat.
 */
export type ServerClock = {
  /** `server_now` respons terakhir (milidetik epoch). */
  server: number;
  /** `performance.now()` saat respons itu diterima. */
  at: number;
};

export function syncClock(serverNow: string): ServerClock {
  return { server: Date.parse(serverNow), at: performance.now() };
}

export function clockNow(clock: ServerClock): number {
  return clock.server + (performance.now() - clock.at);
}

const TICK_MS = 250;

function everyTick(onTick: () => void) {
  const timer = setInterval(onTick, TICK_MS);
  return () => clearInterval(timer);
}

/** Waktu server dalam detik epoch, diperbarui setiap berganti detik. */
export function useServerSeconds(clock: ServerClock): number {
  return useSyncExternalStore(everyTick, () => Math.floor(clockNow(clock) / 1_000));
}

/** Sisa detik sampai `until` (milidetik epoch server), dibulatkan ke atas; 0 tepat saat waktunya. */
export function useSecondsLeft(clock: ServerClock, until: number): number {
  return useSyncExternalStore(everyTick, () => Math.ceil((until - clockNow(clock)) / 1_000));
}

/** Seperti {@link useSecondsLeft} dalam menit, sehingga daftar panjang hanya digambar tiap menit. */
export function useMinutesLeft(clock: ServerClock, until: number): number {
  return useClock(clock, (now) => Math.ceil((until - now) / 60_000));
}

/** Nilai yang bergantung pada jam server; komponennya digambar ulang hanya saat nilainya berubah. */
export function useClock<T extends string | number>(
  clock: ServerClock,
  read: (now: number) => T,
): T {
  return useSyncExternalStore(everyTick, () => read(clockNow(clock)));
}

const JUMP_MS = 2_000;

/**
 * Memanggil `onJump` saat jam perangkat dan `performance.now()` tidak lagi berjalan seiring: jam
 * diganti, atau perangkat baru bangun dari tidur. Pemanggil lalu mengambil ulang waktu server.
 */
export function watchClockJump(onJump: () => void): () => void {
  const drift = () => Date.now() - performance.now();
  let last = drift();
  const timer = setInterval(() => {
    const now = drift();
    if (Math.abs(now - last) <= JUMP_MS) return;
    last = now;
    onJump();
  }, 1_000);
  return () => clearInterval(timer);
}
