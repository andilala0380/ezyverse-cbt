// Ubah status tenant (PLT-01, Q-104). Menangguhkan dan mengakhiri memakai varian destruktif.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";

import type { Tenant } from "../api";
import { useUpdateTenant } from "../queries";
import type { TenantStatus } from "../schema";

export function StatusChangeDialog({
  tenant,
  next,
  onClose,
}: {
  tenant: Tenant;
  next: TenantStatus;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const update = useUpdateTenant();
  const [error, setError] = useState<string | null>(null);
  const confirm = () => {
    setError(null);
    update.mutate(
      { id: tenant.id, body: { status: next } },
      { onSuccess: onClose, onError: (e) => setError(errorMessage(e)) },
    );
  };
  return (
    <ConfirmDialog
      open
      title={t(`tenants.status_change.${next}.title`, { name: tenant.name })}
      description={t(`tenants.status_change.${next}.description`)}
      confirmLabel={t(`tenants.status_change.${next}.confirm`)}
      destructive={next === "suspended" || next === "terminated"}
      pending={update.isPending}
      error={error}
      onConfirm={confirm}
      onCancel={onClose}
    />
  );
}
