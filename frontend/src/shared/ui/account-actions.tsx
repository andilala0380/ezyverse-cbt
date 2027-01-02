// Bagian bersama halaman akun siswa dan guru/staf (Q-144): lencana status, aksi baris, dan dialog
// aktifkan/nonaktifkan/hapus untuk satu akun maupun banyak akun terpilih.
import { useMutation } from "@tanstack/react-query";
import { useId } from "react";
import { useTranslation } from "react-i18next";

import { failureMessage, type BulkResult } from "@/shared/lib/bulk";
import { Badge } from "@/shared/ui/badge";
import { BulkActionDialog, type BulkItem } from "@/shared/ui/bulk-action-dialog";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { HorizontalDotsIcon } from "@/shared/ui/icons";
import { Label } from "@/shared/ui/label";

export const ACCOUNT_ACTIONS = ["activate", "deactivate", "delete"] as const;
export type AccountAction = (typeof ACCOUNT_ACTIONS)[number];

const VARIANTS: Record<string, "default" | "secondary" | "destructive"> = {
  active: "default",
  blocked_violation: "destructive",
};

/** `locked`: login terkunci karena 5 kali salah password (AUTH-02), terpisah dari status akun. */
export function AccountStatusBadge({ status, locked }: { status: string; locked: boolean }) {
  const { t } = useTranslation();
  return (
    <span className="flex flex-wrap items-center gap-1">
      <Badge variant={VARIANTS[status] ?? "secondary"}>
        {t(`common.accounts.status.${status}`, { defaultValue: status })}
      </Badge>
      {locked ? <Badge variant="destructive">{t("common.accounts.locked")}</Badge> : null}
    </span>
  );
}

/** Saringan akun yang login-nya sedang terkunci. */
export function LockedFilter({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  const { t } = useTranslation();
  const id = useId();
  return (
    <div className="flex items-center gap-2">
      <Checkbox id={id} checked={checked} onCheckedChange={(on) => onChange(on)} />
      <Label htmlFor={id}>{t("common.accounts.only_locked")}</Label>
    </div>
  );
}

/** Item menu di luar hak ubah akun, menurut izinnya sendiri. */
export type AccountExtraAction = { label: string; onSelect: () => void };

/**
 * Menu aksi satu akun; tidak tampil bila tidak ada aksi yang diizinkan. Akun terblokir karena pelanggaran tidak ditawari aktifkan atau nonaktifkan:
 * server tidak mengaktifkannya, dan menonaktifkannya menghapus tanda blokir.
 */
export function AccountRowActions({
  name,
  status,
  isProtected = false,
  manage,
  extra,
}: {
  name: string;
  status: string;
  /** Akun yang tidak dapat dinonaktifkan atau dihapus (SET-05). */
  isProtected?: boolean;
  /** `null` tanpa hak mengubah akun. */
  manage: { onEdit: () => void; onAction: (action: AccountAction) => void } | null;
  /** Item menu setelah *Ubah*. */
  extra: readonly AccountExtraAction[];
}) {
  const { t } = useTranslation();
  if (!manage && extra.length === 0) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={<Button variant="ghost" size="icon-sm" />}
        aria-label={t("common.accounts.open", { name })}
      >
        <HorizontalDotsIcon aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        {manage ? (
          <DropdownMenuItem onClick={manage.onEdit}>{t("common.accounts.edit")}</DropdownMenuItem>
        ) : null}
        {extra.map(({ label, onSelect }) => (
          <DropdownMenuItem key={label} onClick={onSelect}>
            {label}
          </DropdownMenuItem>
        ))}
        {manage && status === "inactive" ? (
          <DropdownMenuItem onClick={() => manage.onAction("activate")}>
            {t("common.accounts.activate.action")}
          </DropdownMenuItem>
        ) : null}
        {manage && status === "active" ? (
          <DropdownMenuItem disabled={isProtected} onClick={() => manage.onAction("deactivate")}>
            {t("common.accounts.deactivate.action")}
          </DropdownMenuItem>
        ) : null}
        {manage ? (
          <DropdownMenuItem
            variant="destructive"
            disabled={isProtected}
            onClick={() => manage.onAction("delete")}
          >
            {t("common.accounts.delete.action")}
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** Tombol aksi massal di dalam `BulkSelectControls`. */
export function AccountBulkButtons({
  disabled,
  onAction,
}: {
  disabled: boolean;
  onAction: (action: AccountAction) => void;
}) {
  const { t } = useTranslation();
  return ACCOUNT_ACTIONS.map((action) => (
    <Button
      key={action}
      variant={action === "delete" ? "destructive" : "outline"}
      disabled={disabled}
      onClick={() => onAction(action)}
    >
      {t(`common.accounts.${action}.action`)}
    </Button>
  ));
}

export function AccountConfirmDialog({
  action,
  name,
  run,
  onClose,
}: {
  action: AccountAction;
  name: string;
  run: () => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const mutation = useMutation({ mutationFn: run, onSuccess: onClose });
  return (
    <ConfirmDialog
      open
      destructive={action !== "activate"}
      title={t(`common.accounts.${action}.confirm_title`, { name })}
      description={t(`common.accounts.${action}.description`)}
      confirmLabel={t(`common.accounts.${action}.action`)}
      pending={mutation.isPending}
      error={mutation.error ? failureMessage(mutation.error) : null}
      onConfirm={() => mutation.mutate()}
      onCancel={onClose}
    />
  );
}

export function AccountBulkDialog({
  action,
  items,
  run,
  onDone,
  onClose,
}: {
  action: AccountAction;
  items: readonly BulkItem[];
  run: (id: string) => Promise<unknown>;
  onDone: (result: BulkResult) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const total = items.length;
  return (
    <BulkActionDialog
      items={items}
      texts={{
        title: t(`common.accounts.${action}.bulk_title`, { total }),
        description: t(`common.accounts.${action}.description`),
        confirmCheck: t(`common.accounts.${action}.bulk_check`, { total }),
        confirm: t(`common.accounts.${action}.action`),
        resultTitle: t("common.accounts.result_title"),
        resultSummary: (result) => t("common.accounts.result_summary", result),
      }}
      destructive={action !== "activate"}
      run={run}
      onDone={onDone}
      onClose={onClose}
    />
  );
}
