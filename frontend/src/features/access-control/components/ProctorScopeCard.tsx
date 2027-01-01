// *Cakupan pengawas* (PRD 3.3, ADR-0037): memilih *Hanya yang ditugaskan* baru menolak bila ABAC-05
// ditegakkan, sehingga kartunya selalu menyebut keadaan sebenarnya.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { Label } from "@/shared/ui/label";
import { OptionSelect } from "@/shared/ui/option-select";

import type { ProctorScope } from "../api";
import { useProctorScope, useSetProctorScope } from "../queries";

const SCOPES: readonly ProctorScope[] = ["all_exams", "assigned_only"];
const ID = "proctor-scope";

/** `mode`: mode ABAC-05; `undefined` selama daftar kebijakan dimuat. */
export function ProctorScopeCard({ mode }: { mode: string | undefined }) {
  const { t } = useTranslation();
  const canView = useCan("settings:view");
  const canChange = useCan("settings:security");
  const scope = useProctorScope(canView);
  const save = useSetProctorScope();
  const [asking, setAsking] = useState(false);
  const failed = save.error ? errorMessage(save.error) : null;
  if (!canView) return null;

  const change = (value: string) => {
    const next = SCOPES.find((item) => item === value);
    if (!next || next === scope.data) return;
    save.reset();
    if (next === "assigned_only" && mode === "enforce") setAsking(true);
    else save.mutate(next);
  };
  const close = () => {
    save.reset();
    setAsking(false);
  };
  const restrict = () => save.mutate("assigned_only", { onSuccess: close });
  const state = scope.data === "assigned_only" ? `assigned_${mode}` : "all_exams";

  return (
    <div className="flex flex-col gap-2 rounded-xl border border-border bg-card p-4">
      <Label htmlFor={ID}>{t("access.proctor_scope.title")}</Label>
      {scope.isError ? (
        <div role="alert" className="flex flex-col items-start gap-2 text-sm">
          <p className="text-destructive">{errorMessage(scope.error)}</p>
          <Button variant="outline" size="sm" onClick={() => void scope.refetch()}>
            {t("common.actions.retry")}
          </Button>
        </div>
      ) : (
        <>
          <OptionSelect
            id={ID}
            options={SCOPES.map((value) => ({
              value,
              label: t(`access.proctor_scope.options.${value}`),
            }))}
            value={scope.data ?? null}
            onChange={change}
            placeholder={t("common.status.loading")}
            disabled={!canChange || !scope.data || !mode || save.isPending}
            className="w-full sm:w-64"
          />
          <p role="status" className="text-sm text-muted-foreground">
            {scope.data && mode ? t(`access.proctor_scope.states.${state}`) : null}
          </p>
        </>
      )}
      {failed && !asking ? (
        <p role="alert" className="text-sm text-destructive">
          {failed}
        </p>
      ) : null}
      <ConfirmDialog
        open={asking}
        title={t("access.proctor_scope.confirm_title")}
        description={t("access.proctor_scope.confirm_description")}
        confirmLabel={t("access.proctor_scope.confirm")}
        destructive
        pending={save.isPending}
        error={failed}
        onConfirm={restrict}
        onCancel={close}
      />
    </div>
  );
}
