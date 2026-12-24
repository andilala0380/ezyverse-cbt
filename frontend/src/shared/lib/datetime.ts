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

type WallParts = { year: number; month: number; day: number; hour: number; minute: number };

function wallParts(instant: number, timeZone: string | undefined): WallParts {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).formatToParts(new Date(instant));
  const get = (type: Intl.DateTimeFormatPartTypes) =>
    Number(parts.find((part) => part.type === type)?.value ?? 0);
  return {
    year: get("year"),
    month: get("month"),
    day: get("day"),
    hour: get("hour"),
    minute: get("minute"),
  };
}

/** Selisih jam dinding `timeZone` terhadap UTC pada saat `instant`, dalam menit. */
function offsetMinutes(instant: number, timeZone: string | undefined): number {
  const wall = wallParts(instant, timeZone);
  const asUtc = Date.UTC(wall.year, wall.month - 1, wall.day, wall.hour, wall.minute);
  return Math.round((asUtc - Math.floor(instant / 60_000) * 60_000) / 60_000);
}

const pad = (value: number) => String(value).padStart(2, "0");

/**
 * Nilai isian `datetime-local` ("YYYY-MM-DDTHH:mm") dari waktu RFC 3339, menurut jam dinding
 * zona tenant (FE §14), bukan zona perangkat.
 */
export function toZonedInput(iso: string, timeZone: string | undefined): string {
  const wall = wallParts(new Date(iso).getTime(), timeZone);
  return `${wall.year}-${pad(wall.month)}-${pad(wall.day)}T${pad(wall.hour)}:${pad(wall.minute)}`;
}

/**
 * Isian `datetime-local` yang dibaca sebagai jam dinding zona tenant, menjadi RFC 3339 beroffset
 * (mis. "2026-12-24T08:00:00+07:00"). `null` bila isian tidak lengkap.
 */
export function fromZonedInput(local: string, timeZone: string | undefined): string | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(local);
  if (!match) return null;
  const [year = 0, month = 1, day = 1, hour = 0, minute = 0] = match.slice(1).map(Number);
  const guess = Date.UTC(year, month - 1, day, hour, minute);
  // Dua langkah agar offset diambil pada saat yang benar bila zona punya pergantian jam.
  let offset = offsetMinutes(guess, timeZone);
  offset = offsetMinutes(guess - offset * 60_000, timeZone);
  const sign = offset < 0 ? "-" : "+";
  const abs = Math.abs(offset);
  return `${local}:00${sign}${pad(Math.floor(abs / 60))}:${pad(abs % 60)}`;
}
