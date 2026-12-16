// Layar penuh dan wake lock. Saat sesi diakhiri server (FE §8), aplikasi keluar dari layar penuh dan
// melepas wake lock sebelum kembali ke `/login`. Aplikasi ujian (F1) memegang wake lock lewat sini.

let wakeLock: WakeLockSentinel | null = null;

/** Menahan layar tetap menyala bila browser mendukung; gagal diabaikan. */
export async function holdWakeLock(): Promise<void> {
  if (wakeLock || !("wakeLock" in navigator)) return;
  try {
    wakeLock = await navigator.wakeLock.request("screen");
  } catch {
    wakeLock = null;
  }
}

export async function releaseWakeLock(): Promise<void> {
  const sentinel = wakeLock;
  wakeLock = null;
  await sentinel?.release().catch(() => undefined);
}

export async function exitFullscreen(): Promise<void> {
  if (document.fullscreenElement) await document.exitFullscreen().catch(() => undefined);
}
