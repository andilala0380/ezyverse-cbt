// Enam kartu ringkasan (PRD PRC-01) yang sekaligus menjadi saringan status, seperti v1.6.
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";

import { STATUSES, type Status, type Summary } from "../roster";

const CARDS = ["total", ...STATUSES] as const;

const TONES: Record<Status | "total", string> = {
  total: "text-foreground",
  terjadwal: "text-amber-700 dark:text-amber-400",
  sudah_login: "text-cyan-700 dark:text-cyan-400",
  berlangsung: "text-emerald-700 dark:text-emerald-400",
  diblokir: "text-red-700 dark:text-red-400",
  selesai: "text-blue-700 dark:text-blue-400",
};

export function StatusCards({
  summary,
  selected,
  onSelect,
}: {
  summary: Summary;
  /** `null` = *Total Peserta*. */
  selected: Status | null;
  onSelect: (status: Status | null) => void;
}) {
  const { t } = useTranslation();
  return (
    <div
      role="group"
      aria-label={t("monitoring.status_group")}
      data-status-cards
      className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6"
    >
      {CARDS.map((name) => {
        const status = name === "total" ? null : name;
        const pressed = selected === status;
        return (
          <button
            key={name}
            type="button"
            aria-pressed={pressed}
            // Kartu yang sedang dipilih diklik lagi: kembali ke semua peserta.
            onClick={() => onSelect(pressed ? null : status)}
            className={cn(
              "flex flex-col gap-0.5 rounded-xl border bg-card p-3 text-left transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50",
              pressed ? "border-primary ring-1 ring-primary" : "border-border hover:bg-muted",
            )}
          >
            <span className="text-xs font-medium text-muted-foreground">
              {t(`monitoring.status.${name}`)}
            </span>
            <span className={cn("text-xl font-bold tabular-nums", TONES[name])}>
              {summary[name]}
            </span>
          </button>
        );
      })}
    </div>
  );
}
