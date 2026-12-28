// Pintasan yang ditahan tanpa dihitung pelanggaran (Q-152 a): salin, potong, tempel, cetak, simpan, alat
// pengembang, dan klik kanan.

/** Ctrl atau Cmd: cetak, simpan, lihat sumber. */
const WITH_CTRL = new Set(["p", "s", "u"]);
/** Ctrl + Shift (Cmd + Option di macOS): panel alat pengembang. */
const DEVTOOLS = new Set(["i", "j", "c"]);

function isForbidden(event: KeyboardEvent): boolean {
  if (event.key === "F12") return true;
  if (!event.ctrlKey && !event.metaKey) return false;
  const key = event.key.toLowerCase();
  if (event.shiftKey || (event.metaKey && event.altKey)) return DEVTOOLS.has(key);
  return !event.altKey && WITH_CTRL.has(key);
}

/** Salin dan tempel ditahan di event-nya, sehingga menu sentuh di ponsel ikut tertahan. */
const EVENTS = ["copy", "cut", "paste", "contextmenu"] as const;

/** Hasilnya fungsi untuk berhenti. */
export function blockShortcuts(): () => void {
  const stop = (event: Event) => event.preventDefault();
  const onKey = (event: KeyboardEvent) => {
    if (isForbidden(event)) event.preventDefault();
  };
  for (const name of EVENTS) document.addEventListener(name, stop);
  window.addEventListener("keydown", onKey);
  return () => {
    for (const name of EVENTS) document.removeEventListener(name, stop);
    window.removeEventListener("keydown", onKey);
  };
}
