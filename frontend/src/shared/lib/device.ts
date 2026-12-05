// Identitas perangkat (FE §8). Kunci `gocbt_device_id` sengaja memakai prefix v1.x agar perangkat
// siswa dari v1.6 tetap dikenali setelah migrasi.
export const DEVICE_ID_KEY = "gocbt_device_id";

/** String acak 128-bit (32 karakter heksadesimal). */
export function randomDeviceId(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** `device_id` tersimpan; dibuat sekali bila belum ada atau tidak sah. */
export function getDeviceId(storage: Storage = localStorage): string {
  const saved = storage.getItem(DEVICE_ID_KEY);
  if (saved && /^[0-9a-f]{32}$/.test(saved)) return saved;
  const id = randomDeviceId();
  storage.setItem(DEVICE_ID_KEY, id);
  return id;
}

const BROWSERS: [RegExp, string][] = [
  [/Edg\//, "Edge"],
  [/OPR\//, "Opera"],
  [/SamsungBrowser\//, "Samsung Internet"],
  [/Firefox\//, "Firefox"],
  [/Chrome\//, "Chrome"],
  [/Safari\//, "Safari"],
];

const SYSTEMS: [RegExp, string][] = [
  [/Android/, "Android"],
  [/iPhone|iPad|iPod/, "iOS"],
  [/CrOS/, "ChromeOS"],
  [/Windows/, "Windows"],
  [/Mac OS X|Macintosh/, "macOS"],
  [/Linux/, "Linux"],
];

/** `device_label` dari user agent, misalnya "Chrome · Android" (FE §8). */
export function deviceLabel(userAgent: string = navigator.userAgent): string {
  const browser = BROWSERS.find(([re]) => re.test(userAgent))?.[1];
  const system = SYSTEMS.find(([re]) => re.test(userAgent))?.[1];
  return [browser, system].filter(Boolean).join(" · ");
}
