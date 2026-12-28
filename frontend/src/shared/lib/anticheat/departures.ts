// Pelanggaran: siswa meninggalkan halaman ujian (AC-01). Satu kepergian = satu pelanggaran (Q-152 a,
// ADR-0018): sinyal yang datang bersamaan digabung, dan yang berikutnya baru dihitung setelah siswa
// kembali.

/** Dari yang paling spesifik; dipakai saat beberapa sinyal digabung. */
const TYPES = ["tab_hidden", "fullscreen_exit", "window_blur"] as const;
export type ViolationType = (typeof TYPES)[number];

/** Sinyal dalam rentang ini berasal dari satu kepergian. */
export const MERGE_MS = 1_000;

const isPresent = () => document.visibilityState === "visible" && document.hasFocus();

/**
 * Memanggil `onViolation` sekali untuk setiap kepergian, `MERGE_MS` setelah sinyal pertamanya. Hasilnya
 * fungsi untuk berhenti. Halaman yang dimuat ulang atau ditutup tidak dihitung: halamannya sudah hilang
 * sebelum rentang itu lewat.
 */
export function watchDepartures(
  onViolation: (type: ViolationType, occurredAt: Date) => void,
): () => void {
  let current: { type: ViolationType; at: Date } | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Kepergian terakhir sudah dilaporkan dan siswa belum kembali. */
  let away = false;
  let leavingPage = false;

  function signal(type: ViolationType) {
    if (leavingPage) return;
    if (current) {
      if (TYPES.indexOf(type) < TYPES.indexOf(current.type)) current.type = type;
      return;
    }
    if (away) return;
    current = { type, at: new Date() };
    timer = setTimeout(() => {
      const { type: found, at } = current as { type: ViolationType; at: Date };
      current = null;
      away = !isPresent();
      onViolation(found, at);
    }, MERGE_MS);
  }

  const onBlur = () => signal("window_blur");
  const onFocus = () => {
    if (isPresent()) away = false;
  };
  const onVisibility = () => {
    if (document.visibilityState === "hidden") signal("tab_hidden");
    else onFocus();
  };
  const onFullscreen = () => {
    if (!document.fullscreenElement) signal("fullscreen_exit");
  };
  // Dialog "tinggalkan halaman?" milik browser juga mengambil fokus. Timer baru berjalan lagi setelah
  // dialog itu ditutup.
  const onBeforeUnload = () => {
    leavingPage = true;
    setTimeout(() => {
      leavingPage = false;
    }, MERGE_MS);
  };
  const onPageHide = () => {
    clearTimeout(timer);
    current = null;
  };

  window.addEventListener("blur", onBlur);
  window.addEventListener("focus", onFocus);
  window.addEventListener("beforeunload", onBeforeUnload);
  window.addEventListener("pagehide", onPageHide);
  document.addEventListener("visibilitychange", onVisibility);
  document.addEventListener("fullscreenchange", onFullscreen);
  return () => {
    clearTimeout(timer);
    window.removeEventListener("blur", onBlur);
    window.removeEventListener("focus", onFocus);
    window.removeEventListener("beforeunload", onBeforeUnload);
    window.removeEventListener("pagehide", onPageHide);
    document.removeEventListener("visibilitychange", onVisibility);
    document.removeEventListener("fullscreenchange", onFullscreen);
  };
}
