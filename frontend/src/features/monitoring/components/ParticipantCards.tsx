// Tampilan kartu (PRD PRC-01). Setiap kartu hanya digambar ulang bila pesertanya berubah.
import { memo } from "react";
import { useTranslation } from "react-i18next";

import type { ServerClock } from "@/shared/lib/server-clock";

import type { Action } from "../actions";
import type { Participant } from "../api";
import { ActionsMenu, type OnAction } from "./ActionsMenu";
import { AnswersButton, Flags, Progress, StatusBadge, TimeLeft } from "./cells";

const ParticipantCard = memo(function ParticipantCard({
  participant,
  limit,
  clock,
  onReview,
  allowed,
  onAction,
}: {
  participant: Participant;
  limit: number;
  clock: ServerClock;
  onReview: (participant: Participant) => void;
  allowed: readonly Action[];
  onAction: OnAction;
}) {
  const { t } = useTranslation();
  const place = [participant.class_name, participant.room_name, participant.session_slot_name];
  return (
    <li className="flex flex-col gap-3 rounded-xl border border-border bg-card p-4">
      <div>
        {/* Nama panjang mendapat satu baris penuh; statusnya turun ke bawahnya. */}
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
          <p className="min-w-0 font-medium break-words text-foreground">{participant.name}</p>
          <StatusBadge status={participant.status} />
        </div>
        <p className="mt-0.5 text-xs text-muted-foreground">{place.filter(Boolean).join(" · ")}</p>
      </div>
      <Progress participant={participant} />
      <div className="mt-auto flex flex-wrap items-end justify-between gap-2 text-sm">
        <span className="whitespace-nowrap">
          <span className="text-muted-foreground">{t("monitoring.fields.time_left")}: </span>
          <TimeLeft deadline={participant.deadline} clock={clock} />
        </span>
        {participant.strikes + participant.focus_indicators > 0 ? (
          <Flags participant={participant} limit={limit} />
        ) : null}
        <span className="flex items-center gap-1.5">
          <AnswersButton participant={participant} onReview={onReview} />
          <ActionsMenu participant={participant} allowed={allowed} onAction={onAction} />
        </span>
      </div>
    </li>
  );
});

export function ParticipantCards({
  participants,
  limit,
  clock,
  onReview,
  allowed,
  onAction,
}: {
  participants: readonly Participant[];
  limit: number;
  clock: ServerClock;
  onReview: (participant: Participant) => void;
  allowed: readonly Action[];
  onAction: OnAction;
}) {
  const { t } = useTranslation();
  return (
    <ul
      aria-label={t("monitoring.title")}
      className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4"
    >
      {participants.map((participant) => (
        <ParticipantCard
          key={participant.student_id}
          participant={participant}
          limit={limit}
          clock={clock}
          onReview={onReview}
          allowed={allowed}
          onAction={onAction}
        />
      ))}
    </ul>
  );
}
