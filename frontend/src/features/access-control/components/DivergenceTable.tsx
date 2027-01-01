// Divergensi mode *Dicatat saja* (PRD 3.8, Q-083): akses yang akan ditolak bila kebijakannya
// ditegakkan, terbaru dulu.
import { useId, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { useCursorPager } from "@/shared/lib/cursor";
import { formatDateTime } from "@/shared/lib/datetime";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { Label } from "@/shared/ui/label";
import { OptionSelect } from "@/shared/ui/option-select";

import type { Divergence } from "../api";
import { useDivergences, useScopeExams } from "../queries";

const ANY = "any";
const FILTER_ID = "divergences-policy";

/** `policyIds`: kebijakan yang dapat dipilih di filter. */
export function DivergenceTable({
  policyIds,
  timeZone,
}: {
  policyIds: readonly string[];
  timeZone: string | undefined;
}) {
  const { t, i18n } = useTranslation();
  const titleId = useId();
  const [policyId, setPolicyId] = useState(ANY);
  const pager = useCursorPager();
  const divergences = useDivergences({
    policyId: policyId === ANY ? null : policyId,
    pageSize: pager.pageSize,
    cursor: pager.cursor,
  });
  const items = divergences.data?.items ?? NO_DIVERGENCES;
  const canExams = useCan("exams:view");
  const exams = useScopeExams(canExams && items.some((item) => item.resource_type === "Exam")).data;

  const columns = useMemo(() => {
    const col = dataColumns<Divergence>();
    return col.columns([
      col.accessor("created_at", {
        header: () => t("access.divergences.at"),
        cell: ({ getValue }) => formatDateTime(getValue(), timeZone, i18n.language),
      }),
      col.accessor((row) => row.user.username, {
        id: "user",
        header: () => t("access.fields.user"),
      }),
      col.accessor("action", {
        header: () => t("access.divergences.action"),
        cell: ({ getValue }) => <span className="font-mono">{getValue()}</span>,
      }),
      col.accessor("resource_type", {
        header: () => t("access.divergences.resource"),
        cell: ({ row: { original } }) => {
          const type = t(`access.divergences.resources.${original.resource_type}`, {
            defaultValue: original.resource_type,
          });
          const title = exams?.find((exam) => exam.id === original.resource_id)?.title;
          return title ? `${type} · ${title}` : type;
        },
      }),
      col.accessor((row) => row.policy_ids.join(", "), {
        id: "policies",
        header: () => t("access.divergences.policies"),
        cell: ({ getValue }) => <span className="font-mono">{getValue()}</span>,
      }),
    ]);
  }, [t, i18n.language, timeZone, exams]);

  return (
    <section aria-labelledby={titleId} className="flex flex-col gap-3">
      <div>
        <h2 id={titleId} className="text-base font-semibold text-foreground">
          {t("access.divergences.title")}
        </h2>
        <p className="text-sm text-muted-foreground">{t("access.divergences.note")}</p>
      </div>
      <div className="flex flex-col items-start gap-1.5">
        <Label htmlFor={FILTER_ID}>{t("access.divergences.policy")}</Label>
        <OptionSelect
          id={FILTER_ID}
          options={[
            { value: ANY, label: t("access.divergences.any_policy") },
            ...policyIds.map((id) => ({ value: id, label: id })),
          ]}
          value={policyId}
          onChange={(value) => {
            setPolicyId(value);
            pager.reset();
          }}
        />
      </div>
      <DataTable
        caption={t("access.divergences.title")}
        columns={columns}
        data={items}
        getRowId={(row) => row.id}
        loading={divergences.isPending}
        error={divergences.error ? errorMessage(divergences.error) : null}
        onRetry={() => void divergences.refetch()}
        emptyText={t("access.divergences.empty")}
        pagination={{ pager, nextCursor: divergences.data?.next_cursor }}
      />
    </section>
  );
}

const NO_DIVERGENCES: Divergence[] = [];
