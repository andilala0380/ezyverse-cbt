// Menu aksi pengawas pada satu peserta (PRD PRC-03..08). Tidak tampil bila tidak ada yang berlaku.
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { HorizontalDotsIcon } from "@/shared/ui/icons";

import { applicable, type Action } from "../actions";
import type { Participant } from "../api";

export type OnAction = (participant: Participant, action: Action) => void;

export function ActionsMenu({
  participant,
  allowed,
  onAction,
}: {
  participant: Participant;
  /** Aksi yang diizinkan bagi pengguna ini, sebelum status peserta diperiksa. */
  allowed: readonly Action[];
  onAction: OnAction;
}) {
  const { t } = useTranslation();
  const actions = applicable(allowed, participant);
  if (actions.length === 0) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={<Button variant="outline" size="icon-sm" />}
        aria-label={t("monitoring.actions.open", { name: participant.name })}
        data-actions-of={participant.student_id}
      >
        <HorizontalDotsIcon aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-40">
        {actions.map((action) => (
          <DropdownMenuItem
            key={action}
            variant={action === "force_submit" || action === "kick" ? "destructive" : "default"}
            onClick={() => onAction(participant, action)}
          >
            {t(`monitoring.actions.${action}`)}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
