// Layar penuh dan wake lock. Saat sesi diakhiri server (FE §8), aplikasi keluar dari layar penuh dan
// melepas wake lock sebelum kembali ke `/login`. Aplikasi ujian (F1) memegang wake lock lewat sini.

let wakeLock: WakeLockSentinel | null = null;

/** Menahan layar tetap menyala bila browser mendukung; gagal diabaikan. */
export async function holdWakeLock(): Promise<void> {
  // Browser melepasnya sendiri saat halaman tersembunyi.
  if ((wakeLock && !wakeLock.released) || !("wakeLock" in navigator)) return;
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

/**
 * Browser yang dimintai layar penuh. iPhone tidak mendukungnya, dan Safe Exam Browser sudah
 * memaksakannya sendiri (FE §11.7; Q-152 a).
 */
export function wantsFullscreen(): boolean {
  return (
    document.fullscreenEnabled === true && !/\bSEB\/|SafeExamBrowser/.test(navigator.userAgent)
  );
}

/** Harus dipanggil dari klik siswa. `false` bila browser menolak. */
export async function enterFullscreen(): Promise<boolean> {
  if (!wantsFullscreen()) return false;
  if (document.fullscreenElement) return true;
  return document.documentElement.requestFullscreen({ navigationUI: "hide" }).then(
    () => true,
    () => false,
  );
}

export async function exitFullscreen(): Promise<void> {
  if (document.fullscreenElement) await document.exitFullscreen().catch(() => undefined);
}
