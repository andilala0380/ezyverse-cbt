// Tanggal dan jam dalam zona waktu tenant (FE §14), bukan zona perangkat.

/** Mis. "Rab, 23 Des 2026 08.00" (id) dalam zona `timeZone`. */
export function formatDateTime(
  iso: string,
  timeZone: string | undefined,
  language: string,
): string {
  return new Intl.DateTimeFormat(language === "en" ? "en-GB" : "id-ID", {
    weekday: "short",
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    timeZone,
  }).format(new Date(iso));
}

/** Hanya jam, mis. "10.30" (id). */
export function formatTime(iso: string, timeZone: string | undefined, language: string): string {
  return new Intl.DateTimeFormat(language === "en" ? "en-GB" : "id-ID", {
    hour: "2-digit",
    minute: "2-digit",
    timeZone,
  }).format(new Date(iso));
}
