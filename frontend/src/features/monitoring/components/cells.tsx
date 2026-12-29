// Isian satu peserta yang sama di tampilan kartu dan tabel.
import { useTranslation } from "react-i18next";

import { useMinutesLeft, type ServerClock } from "@/shared/lib/server-clock";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";

import type { Participant } from "../api";

const VARIANTS: Record<string, "default" | "secondary" | "destructive" | "outline"> = {
  terjadwal: "outline",
  sudah_login: "secondary",
  berlangsung: "default",
  diblokir: "destructive",
  selesai: "secondary",
};

export function StatusBadge({ status }: { status: string }) {
  const { t } = useTranslation();
  return <Badge variant={VARIANTS[status] ?? "outline"}>{t(`monitoring.status.${status}`)}</Badge>;
}

export function Progress({ participant }: { participant: Participant }) {
  const { t } = useTranslation();
  const { answered, doubtful, question_count: total } = participant;
  const percent = total > 0 ? Math.min(100, (answered / total) * 100) : 0;
  return (
    <div className="flex min-w-32 flex-col gap-1">
      <span className="text-sm text-foreground tabular-nums">
        {t("monitoring.progress", { answered, total })}
      </span>
      <span aria-hidden="true" className="h-1.5 overflow-hidden rounded-full bg-muted">
        <span className="block h-full bg-primary" style={{ width: `${percent}%` }} />
      </span>
      {doubtful > 0 ? (
        <span className="text-xs text-muted-foreground">
          {t("monitoring.doubtful", { total: doubtful })}
        </span>
      ) : null}
    </div>
  );
}

function Minutes({ clock, until }: { clock: ServerClock; until: number }) {
  const { t } = useTranslation();
  const minutes = useMinutesLeft(clock, until);
  return (
    <span className="tabular-nums">
      {minutes > 0 ? t("monitoring.time.left", { minutes }) : t("monitoring.time.over")}
    </span>
  );
}

/** Kosong bila peserta tidak sedang mengerjakan, atau tenggatnya belum dimuat. */
export function TimeLeft({
  deadline,
  clock,
}: {
  deadline: string | null | undefined;
  clock: ServerClock;
}) {
  if (!deadline) return <span className="text-muted-foreground">–</span>;
  return <Minutes clock={clock} until={Date.parse(deadline)} />;
}

/** Peserta yang belum pernah mulai tidak punya jawaban. */
export function AnswersButton({
  participant,
  onReview,
}: {
  participant: Participant;
  onReview: (participant: Participant) => void;
}) {
  const { t } = useTranslation();
  if (!participant.participant_id) return null;
  return (
    <Button
      variant="outline"
      size="sm"
      aria-label={t("monitoring.answers.title", { name: participant.name })}
      onClick={() => onReview(participant)}
    >
      {t("monitoring.answers.open")}
    </Button>
  );
}

export function Flags({ participant, limit }: { participant: Participant; limit: number }) {
  const { t } = useTranslation();
  const { strikes, focus_indicators: indicators } = participant;
  if (strikes === 0 && indicators === 0) return <span className="text-muted-foreground">–</span>;
  return (
    <div className="flex flex-col items-start gap-1">
      {strikes > 0 ? (
        <Badge variant="destructive">{t("monitoring.strikes", { strikes, limit })}</Badge>
      ) : null}
      {indicators > 0 ? (
        <Badge variant="outline">{t("monitoring.focus_indicators", { total: indicators })}</Badge>
      ) : null}
    </div>
  );
}
