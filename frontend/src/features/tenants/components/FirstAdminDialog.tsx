// Admin pertama tenant baru (Q-102): password hanya dikembalikan sekali dan hanya ada di memori
// selama dialog terbuka; tidak disimpan di cache dan tidak ditulis ke log.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

import type { CreatedTenant } from "../api";

export function FirstAdminDialog({
  created,
  onClose,
}: {
  created: CreatedTenant;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  const copy = () =>
    void navigator.clipboard.writeText(created.admin.password).then(
      () => setCopied(true),
      () => setCopied(false),
    );
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent role="alertdialog">
        <DialogHeader>
          <DialogTitle>{t("tenants.first_admin.title", { name: created.tenant.name })}</DialogTitle>
          <DialogDescription>{t("tenants.first_admin.warning")}</DialogDescription>
        </DialogHeader>
        <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
          <dt className="text-muted-foreground">{t("tenants.fields.admin_username")}</dt>
          <dd className="font-mono">{created.admin.username}</dd>
          <dt className="text-muted-foreground">{t("tenants.first_admin.password")}</dt>
          <dd className="font-mono break-all">{created.admin.password}</dd>
        </dl>
        <p role="status" className="text-sm text-muted-foreground">
          {copied ? t("tenants.first_admin.copied") : ""}
        </p>
        <DialogFooter>
          <Button variant="outline" onClick={copy}>
            {t("tenants.first_admin.copy")}
          </Button>
          <Button onClick={onClose}>{t("tenants.first_admin.done")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
