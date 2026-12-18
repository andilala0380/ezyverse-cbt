// Impersonasi berizin (PLT-04, Q-101, Q-107 a): alasan wajib, berakhir 60 menit kemudian. Tab
// tenant dibuka langsung di handler klik agar tidak diblokir pemblokir popup; token diserahkan
// lewat `postMessage` setelah terbit dan tidak disimpan di konsol.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { openImpersonationTab } from "@/shared/lib/impersonation";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Textarea } from "@/shared/ui/textarea";

import { impersonate, type Tenant } from "../api";

const REASON_ID = "impersonate-reason";
const REQUIRED = "required";

export function ImpersonateDialog({ tenant, onClose }: { tenant: Tenant; onClose: () => void }) {
  const { t } = useTranslation();
  const [reason, setReason] = useState("");
  const [invalid, setInvalid] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const start = () => {
    setError(null);
    const trimmed = reason.trim();
    setInvalid(!trimmed);
    if (!trimmed || !tenant.default_host) return;
    const handoff = openImpersonationTab(tenant.default_host);
    if (!handoff) {
      setError(t("tenants.impersonate.popup_blocked"));
      return;
    }
    setPending(true);
    impersonate(tenant.id, trimmed).then(
      (started) => {
        handoff.deliver({ access_token: started.access_token, ends_at: started.ends_at });
        onClose();
      },
      (e: unknown) => {
        handoff.cancel();
        setPending(false);
        setError(errorMessage(e));
      },
    );
  };

  return (
    <FormDialog
      open
      title={t("tenants.impersonate.title", { name: tenant.name })}
      description={t("tenants.impersonate.description")}
      submitLabel={t("tenants.impersonate.submit")}
      dirty={reason.trim() !== ""}
      pending={pending}
      error={error}
      onSubmit={(event) => {
        event.preventDefault();
        start();
      }}
      onClose={onClose}
    >
      <FormField
        id={REASON_ID}
        label={t("tenants.impersonate.reason")}
        hint={t("tenants.impersonate.reason_hint")}
        error={invalid ? REQUIRED : undefined}
      >
        <Textarea
          id={REASON_ID}
          value={reason}
          onChange={(event) => setReason(event.target.value)}
          aria-invalid={invalid}
          aria-describedby={describedBy(REASON_ID, { hint: true, error: invalid })}
          rows={3}
        />
      </FormField>
    </FormDialog>
  );
}
