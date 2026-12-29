// Tampilan tabel (PRD PRC-01), urut kelas lalu nama dari server.
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import type { ServerClock } from "@/shared/lib/server-clock";
import { DataTable, dataColumns, type DataTablePager } from "@/shared/ui/data-table";

import type { Participant } from "../api";
import { AnswersButton, Flags, Progress, StatusBadge, TimeLeft } from "./cells";

export function ParticipantTable({
  participants,
  limit,
  clock,
  onReview,
  pagination,
}: {
  participants: readonly Participant[];
  limit: number;
  clock: ServerClock;
  onReview: (participant: Participant) => void;
  pagination: DataTablePager;
}) {
  const { t } = useTranslation();
  const columns = useMemo(() => {
    const col = dataColumns<Participant>();
    const none = <span className="text-muted-foreground">–</span>;
    return col.columns([
      col.accessor("name", {
        header: () => t("monitoring.fields.name"),
        cell: ({ row }) => (
          <div>
            <p className="font-medium text-foreground">{row.original.name}</p>
            <p className="text-xs text-muted-foreground">
              {row.original.nisn ?? row.original.username}
            </p>
          </div>
        ),
      }),
      col.accessor("class_name", { header: () => t("monitoring.fields.class") }),
      col.accessor("room_name", {
        header: () => t("monitoring.fields.room"),
        cell: ({ getValue }) => getValue() ?? none,
      }),
      col.accessor("session_slot_name", {
        header: () => t("monitoring.fields.session"),
        cell: ({ getValue }) => getValue() ?? none,
      }),
      col.accessor("status", {
        header: () => t("monitoring.fields.status"),
        cell: ({ getValue }) => <StatusBadge status={getValue()} />,
      }),
      col.accessor("answered", {
        header: () => t("monitoring.fields.progress"),
        cell: ({ row }) => <Progress participant={row.original} />,
      }),
      col.accessor("deadline", {
        header: () => t("monitoring.fields.time_left"),
        cell: ({ getValue }) => <TimeLeft deadline={getValue()} clock={clock} />,
      }),
      col.accessor("strikes", {
        header: () => t("monitoring.fields.flags"),
        cell: ({ row }) => <Flags participant={row.original} limit={limit} />,
      }),
      col.display({
        id: "answers",
        header: () => <span className="sr-only">{t("monitoring.answers.open")}</span>,
        cell: ({ row }) => <AnswersButton participant={row.original} onReview={onReview} />,
      }),
    ]);
  }, [t, limit, clock, onReview]);
  return (
    <DataTable
      caption={t("monitoring.title")}
      columns={columns}
      data={participants}
      getRowId={(row) => row.student_id}
      loading={false}
      error={null}
      onRetry={() => undefined}
      emptyText=""
      pagination={pagination}
    />
  );
}
