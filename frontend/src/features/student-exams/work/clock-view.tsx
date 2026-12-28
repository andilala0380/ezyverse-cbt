// Sisa waktu dan jam (PRD STU-03; FE §11.2), keduanya dari jam server. Masing-masing memperbarui diri
// sendiri tiap detik agar soal tidak ikut dirender ulang.
import { useEffect, useEffectEvent } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";
import { type ServerClock, useSecondsLeft, useServerSeconds } from "@/shared/lib/server-clock";

const LOW_SECONDS = 5 * 60;

const pad = (value: number) => String(value).padStart(2, "0");

/** 5025 → "1:23:45"; 299 → "04:59". */
export function formatLeft(seconds: number): string {
  const left = Math.max(0, seconds);
  const hours = Math.floor(left / 3_600);
  const rest = `${pad(Math.floor((left % 3_600) / 60))}:${pad(left % 60)}`;
  return hours > 0 ? `${hours}:${rest}` : rest;
}

export function Countdown({
  clock,
  deadline,
  onExpire,
}: {
  clock: ServerClock;
  /** Tenggat dari server (RFC 3339). */
  deadline: string;
  onExpire: () => void;
}) {
  const { t } = useTranslation();
  const left = useSecondsLeft(clock, Date.parse(deadline));
  const over = left <= 0;
  const low = left <= LOW_SECONDS;
  const expire = useEffectEvent(onExpire);
  useEffect(() => {
    if (over) expire();
  }, [over]);
  return (
    <div
      className={cn(
        "flex items-baseline gap-2 rounded-lg border px-3 py-1.5",
        low ? "border-destructive text-destructive" : "border-border",
      )}
    >
      <span className="hidden text-xs sm:inline">{t("student_exams.work.time_left")}</span>
      <span
        role="timer"
        aria-label={t("student_exams.work.time_left")}
        className="font-mono text-base font-semibold tabular-nums"
      >
        {formatLeft(left)}
      </span>
      <span role="status" className="sr-only">
        {low && !over ? t("student_exams.work.time_low") : null}
      </span>
    </div>
  );
}

export function WallClock({ clock, timeZone }: { clock: ServerClock; timeZone?: string }) {
  const { t, i18n } = useTranslation();
  const now = new Date(useServerSeconds(clock) * 1_000);
  const text = new Intl.DateTimeFormat(i18n.language === "en" ? "en-GB" : "id-ID", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    timeZone,
  }).format(now);
  return (
    <time
      dateTime={now.toISOString()}
      aria-label={t("student_exams.work.clock", { time: text })}
      className="hidden font-mono text-sm text-muted-foreground tabular-nums sm:inline"
    >
      {text}
    </time>
  );
}
