// Tab Kebijakan (PRD 3.5, Q-098): mode setiap kebijakan ditampilkan; mengubah mode menyusul di
// Tahap B/C (TASKLIST F0-25).
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { Badge } from "@/shared/ui/badge";
import { DataTable, dataColumns } from "@/shared/ui/data-table";

import type { Policy } from "../api";
import { usePolicies } from "../queries";

function ModeBadge({ mode }: { mode: string }) {
  const { t } = useTranslation();
  const variant = mode === "enforce" ? "default" : mode === "shadow" ? "secondary" : "outline";
  return <Badge variant={variant}>{t(`access.policies.modes.${mode}`)}</Badge>;
}

export function PoliciesTab() {
  const { t } = useTranslation();
  const policies = usePolicies();

  const columns = useMemo(() => {
    const col = dataColumns<Policy>();
    return col.columns([
      col.accessor("id", {
        header: () => t("access.policies.id"),
        cell: ({ getValue }) => <span className="font-mono">{getValue()}</span>,
      }),
      col.accessor("mode", {
        header: () => t("access.policies.mode"),
        cell: ({ getValue }) => <ModeBadge mode={getValue()} />,
      }),
      col.accessor("default_mode", {
        header: () => t("access.policies.default_mode"),
        cell: ({ getValue }) => <ModeBadge mode={getValue()} />,
      }),
      col.accessor("locked", {
        header: () => t("access.policies.locked"),
        cell: ({ getValue }) => (getValue() ? t("access.policies.locked_yes") : "–"),
      }),
    ]);
  }, [t]);

  return (
    <div className="flex flex-col gap-3">
      <p className="text-sm text-muted-foreground">{t("access.policies.note")}</p>
      <DataTable
        caption={t("access.tabs.policies")}
        columns={columns}
        data={policies.data ?? NO_POLICIES}
        getRowId={(row) => row.id}
        loading={policies.isPending}
        error={policies.error ? errorMessage(policies.error) : null}
        onRetry={() => void policies.refetch()}
        emptyText={t("access.policies.empty")}
      />
    </div>
  );
}

const NO_POLICIES: Policy[] = [];
