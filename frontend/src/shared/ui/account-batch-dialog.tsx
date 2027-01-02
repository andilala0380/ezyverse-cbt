// Dialog aksi akun yang diproses server per potongan (PRD AUTH-02, AUTH-10, 9; FE §17): konfirmasi,
// kemajuan, lalu hasil beserta alasan yang dilewati. Lebih dari satu akun memakai konfirmasi kedua.
import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { unlockAccounts } from "@/shared/lib/accounts";
import type { Batch } from "@/shared/lib/bulk";
import { useBatches } from "@/shared/lib/use-batches";
import {
  BatchProgressView,
  BulkItemList,
  BulkResultView,
  type BulkItem,
} from "@/shared/ui/bulk-action-dialog";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { Label } from "@/shared/ui/label";

export type AccountOutcome = {
  processed: string[];
  skipped: { id: string; reason: string }[];
};

const SURE_ID = "account-batch-sure";

export function AccountBatchDialog<R extends AccountOutcome>({
  items,
  texts,
  destructive = false,
  send,
  onChanged,
  onClose,
  children,
  resultNote,
}: {
  items: readonly BulkItem[];
  texts: {
    title: string;
    description: string;
    /** Kalimat kotak centang konfirmasi kedua. */
    confirmCheck: string;
    confirm: string;
  };
  destructive?: boolean;
  send: (batch: Batch) => Promise<R>;
  /** ID yang sudah diproses; juga dipanggil bila permintaannya terhenti di tengah. */
  onChanged: (processed: string[]) => void;
  onClose: () => void;
  /** Keterangan tambahan sebelum konfirmasi. */
  children?: ReactNode;
  /** Keterangan tambahan pada hasil. */
  resultNote?: (results: readonly R[], labelOf: (id: string) => string) => ReactNode;
}) {
  const { t } = useTranslation();
  // Daftar saat dialog dibuka: pilihan di halaman berubah begitu akun selesai diproses.
  const [targets] = useState(items);
  const many = targets.length > 1;
  const [sure, setSure] = useState(!many);
  const batch = useBatches(send, (results) =>
    onChanged(results.flatMap((result) => result.processed)),
  );
  const labels = new Map(targets.map((item) => [item.id, item.label]));
  const labelOf = (id: string) => labels.get(id) ?? id;

  const result = (results: readonly R[]) => {
    const skipped = results.flatMap((one) => one.skipped);
    return (
      <BulkResultView
        title={t("common.accounts.result_title")}
        summary={t("common.accounts.result_summary", {
          processed: results.flatMap((one) => one.processed).length,
          skipped: skipped.length,
        })}
        skipped={skipped.map(({ id, reason }) => ({
          id,
          label: labelOf(id),
          message: t(`common.accounts.skip_reason.${reason}`),
        }))}
        onClose={onClose}
      >
        {resultNote?.(results, labelOf)}
      </BulkResultView>
    );
  };

  return (
    <Dialog open onOpenChange={(next) => !next && !batch.pending && onClose()}>
      <DialogContent role="alertdialog">
        {batch.results ? (
          result(batch.results)
        ) : batch.started ? (
          <BatchProgressView
            title={texts.title}
            progress={batch.progress}
            pending={batch.pending}
            interrupted={t("common.bulk.interrupted", batch.progress)}
            error={batch.error}
            onRetry={batch.resume}
            onClose={onClose}
          />
        ) : (
          <>
            <DialogHeader>
              <DialogTitle className="pr-6">{texts.title}</DialogTitle>
              <DialogDescription>{texts.description}</DialogDescription>
            </DialogHeader>
            {children}
            {many ? (
              <>
                <BulkItemList items={targets} />
                <div className="flex items-center gap-2">
                  <Checkbox id={SURE_ID} checked={sure} onCheckedChange={(on) => setSure(on)} />
                  <Label htmlFor={SURE_ID}>{texts.confirmCheck}</Label>
                </div>
              </>
            ) : null}
            <DialogFooter>
              <Button variant="outline" onClick={onClose}>
                {t("common.actions.cancel")}
              </Button>
              <Button
                variant={destructive ? "destructive" : "default"}
                disabled={!sure}
                onClick={() => batch.start(targets.map((item) => item.id))}
              >
                {texts.confirm}
              </Button>
            </DialogFooter>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}

/** *Buka Kunci* satu atau banyak akun. `items` memakai ID akun login. */
export function AccountUnlockDialog({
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
      texts={{
        title:
          total === 1
            ? t("common.accounts.unlock.confirm_title", { name: items[0]?.label })
            : t("common.accounts.unlock.bulk_title", { total }),
        description: t("common.accounts.unlock.description"),
        confirmCheck: t("common.accounts.unlock.bulk_check", { total }),
        confirm: t("common.accounts.unlock.action"),
      }}
      send={(batch) => unlockAccounts(batch.ids)}
      onChanged={onChanged}
      onClose={onClose}
    />
  );
}
