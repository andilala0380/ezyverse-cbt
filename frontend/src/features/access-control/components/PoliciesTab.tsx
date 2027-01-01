// Tab Kebijakan (PRD 3.5, 3.8; Q-098, Q-180, ADR-0037): cakupan pengawas, mode setiap kebijakan, dan
// akses yang akan ditolak. Menegakkan selalu lewat konfirmasi; mode lain langsung berlaku.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { Badge } from "@/shared/ui/badge";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { OptionSelect } from "@/shared/ui/option-select";

import type { Policy, PolicyMode } from "../api";
import { usePolicies, useProctorScope, useSetPolicyMode } from "../queries";
import { DivergenceTable } from "./DivergenceTable";
import { EnforceDialog } from "./EnforceDialog";
import { ProctorScopeCard } from "./ProctorScopeCard";

/** Kebijakan yang mengikuti cakupan pengawas (PRD 3.5). */
const ASSIGNMENT_POLICY = "ABAC-05";
const MODES: readonly PolicyMode[] = ["off", "shadow", "enforce"];

function ModeBadge({ mode }: { mode: string }) {
  const { t } = useTranslation();
  const variant = mode === "enforce" ? "default" : mode === "shadow" ? "secondary" : "outline";
  return <Badge variant={variant}>{t(`access.policies.modes.${mode}`)}</Badge>;
}

export function PoliciesTab({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const policies = usePolicies();
  const canReview = useCan("access:review");
  const scope = useProctorScope(useCan("settings:view"));
  const { mutate, reset, isPending, error } = useSetPolicyMode();
  const [enforcing, setEnforcing] = useState<string | null>(null);
  const failed = error ? errorMessage(error) : null;
  const items = policies.data ?? NO_POLICIES;

  const columns = useMemo(() => {
    const col = dataColumns<Policy>();
    return col.columns([
      col.accessor("id", {
        header: () => t("access.policies.id"),
        cell: ({ getValue }) => <span className="font-mono">{getValue()}</span>,
      }),
      col.accessor((row) => row.id, {
        id: "name",
        header: () => t("access.policies.name"),
        cell: ({ getValue }) => t(`access.policies.names.${getValue()}`, { defaultValue: "–" }),
      }),
      col.accessor("mode", {
        header: () => t("access.policies.mode"),
        cell: ({ row: { original: policy } }) =>
          policy.locked ? (
            <ModeBadge mode={policy.mode} />
          ) : (
            <OptionSelect
              label={t("access.policies.mode_label", { id: policy.id })}
              options={MODES.map((mode) => ({
                value: mode,
                label: t(`access.policies.modes.${mode}`),
              }))}
              value={policy.mode}
              disabled={isPending}
              onChange={(value) => {
                const mode = MODES.find((item) => item === value);
                if (!mode || mode === policy.mode) return;
                reset();
                if (mode === "enforce") setEnforcing(policy.id);
                else mutate({ id: policy.id, mode });
              }}
            />
          ),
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
  }, [t, isPending, mutate, reset]);

  const close = () => {
    reset();
    setEnforcing(null);
  };
  const enforce = (id: string) => mutate({ id, mode: "enforce" }, { onSuccess: close });

  return (
    <div className="flex flex-col gap-6">
      <ProctorScopeCard mode={items.find((policy) => policy.id === ASSIGNMENT_POLICY)?.mode} />
      <div className="flex flex-col gap-3">
        <p className="text-sm text-muted-foreground">{t("access.policies.note")}</p>
        {failed && !enforcing ? (
          <p role="alert" className="text-sm text-destructive">
            {failed}
          </p>
        ) : null}
        <DataTable
          caption={t("access.tabs.policies")}
          columns={columns}
          data={items}
          getRowId={(row) => row.id}
          loading={policies.isPending}
          error={policies.error ? errorMessage(policies.error) : null}
          onRetry={() => void policies.refetch()}
          emptyText={t("access.policies.empty")}
        />
      </div>
      {canReview ? (
        <DivergenceTable
          policyIds={items.filter((policy) => !policy.locked).map((policy) => policy.id)}
          timeZone={timeZone}
        />
      ) : null}
      {enforcing ? (
        <EnforceDialog
          policyId={enforcing}
          allExams={enforcing === ASSIGNMENT_POLICY && scope.data === "all_exams"}
          pending={isPending}
          error={failed}
          onConfirm={() => enforce(enforcing)}
          onCancel={close}
        />
      ) : null}
    </div>
  );
}

const NO_POLICIES: Policy[] = [];
