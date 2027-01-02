// Dialog *Buat Password Baru* (PRD AUTH-10; Q-182): satu atau banyak siswa. Password barunya tidak
// ada di jawaban server.
import { useTranslation } from "react-i18next";

import { AccountBatchDialog } from "@/shared/ui/account-batch-dialog";
import type { BulkItem } from "@/shared/ui/bulk-action-dialog";

import { resetPasswords } from "../api";

export function ResetPasswordDialog({
  items,
  onChanged,
  onClose,
}: {
  items: readonly BulkItem[];
  onChanged: (processed: string[]) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const total = items.length;
  return (
    <AccountBatchDialog
      items={items}
      destructive
      texts={{
        title:
          total === 1
            ? t("students.reset_password.confirm_title", { name: items[0]?.label })
            : t("students.reset_password.bulk_title", { total }),
        description: t("students.reset_password.description"),
        confirmCheck: t("students.reset_password.bulk_check", { total }),
        confirm: t("students.reset_password.action"),
      }}
      send={(batch) => resetPasswords(batch.ids, batch.key)}
      onChanged={onChanged}
      onClose={onClose}
      resultNote={(results, labelOf) => {
        const kept = results.flatMap((result) => result.sessions_kept);
        return kept.length > 0 ? (
          <div className="flex flex-col gap-2 text-sm">
            <p>{t("students.reset_password.sessions_kept")}</p>
            <ul className="max-h-40 overflow-y-auto rounded-md border border-border">
              {kept.map((id) => (
                <li key={id} className="border-b border-border px-3 py-2 last:border-0">
                  {labelOf(id)}
                </li>
              ))}
            </ul>
          </div>
        ) : null;
      }}
    >
      {/* Dihapus saat Kartu Login bisa dicetak (F3-06.3). */}
      <p className="rounded-md border border-border bg-muted px-3 py-2 text-sm">
        {t("students.reset_password.not_visible")}
      </p>
    </AccountBatchDialog>
  );
}
