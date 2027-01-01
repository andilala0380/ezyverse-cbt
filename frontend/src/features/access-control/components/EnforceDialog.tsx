// Menegakkan satu kebijakan (PRD 3.8, ADR-0037): konfirmasinya menampilkan akses terbaru yang akan
// ditolak, per pengguna.
import { useId } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";

import type { Divergence } from "../api";
import { useDivergences } from "../queries";

const RECENT = 50;

/** Izin tanpa ganda setiap pengguna, urut kejadian terbaru. */
function byUser(items: readonly Divergence[]) {
  const users = new Map<string, { username: string; actions: Set<string> }>();
  for (const { user, action, shadow_decision } of items) {
    if (shadow_decision !== "deny") continue;
    const found = users.get(user.id) ?? { username: user.username, actions: new Set() };
    found.actions.add(action);
    users.set(user.id, found);
  }
  return [...users.entries()];
}

export function EnforceDialog({
  policyId,
  allExams,
  pending,
  error,
  onConfirm,
  onCancel,
}: {
  policyId: string;
  /** ABAC-05 selama cakupan pengawas *Semua ujian*: belum menolak siapa pun. */
  allExams: boolean;
  pending: boolean;
  error: string | null;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const labelId = useId();
  const canReview = useCan("access:review");
  const recent = useDivergences({ policyId, pageSize: RECENT }, canReview);
  const users = byUser(recent.data?.items ?? []);
  return (
    <ConfirmDialog
      open
      title={t("access.policies.enforce_title", { id: policyId })}
      description={t("access.policies.enforce_description", {
        name: t(`access.policies.names.${policyId}`, { defaultValue: policyId }),
      })}
      confirmLabel={t("access.policies.enforce")}
      destructive
      pending={pending}
      blocked={canReview && !recent.isSuccess}
      error={error}
      onConfirm={onConfirm}
      onCancel={onCancel}
    >
      <div className="flex flex-col gap-3 text-sm">
        {allExams ? <p>{t("access.policies.enforce_all_exams")}</p> : null}
        {canReview ? (
          <div aria-live="polite" aria-busy={recent.isPending}>
            {recent.isPending ? (
              <p className="text-muted-foreground">{t("access.policies.enforce_loading")}</p>
            ) : recent.isError ? (
              <div className="flex flex-col items-start gap-2">
                <p className="text-destructive">{errorMessage(recent.error)}</p>
                <Button variant="outline" size="sm" onClick={() => void recent.refetch()}>
                  {t("common.actions.retry")}
                </Button>
              </div>
            ) : users.length === 0 ? (
              <p>{t("access.policies.enforce_none")}</p>
            ) : (
              <div className="flex flex-col gap-2">
                <p id={labelId} className="font-medium">
                  {t("access.policies.enforce_affected")}
                </p>
                <ul
                  aria-labelledby={labelId}
                  // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
                  tabIndex={0}
                  className="max-h-48 list-disc overflow-y-auto rounded-lg border border-border py-2 pr-3 pl-7 outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
                >
                  {users.map(([id, { username, actions }]) => (
                    <li key={id}>
                      {t("access.policies.enforce_affected_user", {
                        user: username,
                        actions: [...actions].join(", "),
                      })}
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </div>
        ) : null}
        <p className="text-muted-foreground">{t("access.policies.enforce_advice")}</p>
      </div>
    </ConfirmDialog>
  );
}
