// Hapus massal data master (Q-138 opsi a; FE §17): daftar item terpilih dengan pencarian dan jumlah,
// konfirmasi kedua, lalu `DELETE` per item berurutan. Hasil: `processed` dan `skipped` beserta
// alasan dari server (PRD 9).
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { runEach, type BulkResult } from "@/shared/lib/bulk";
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
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";

export type BulkItem = { id: string; label: string };

export function BulkDeleteDialog({
  items,
  remove,
  onDone,
  onClose,
}: {
  items: readonly BulkItem[];
  remove: (id: string) => Promise<unknown>;
  /** Dipanggil sekali setelah semua item diproses. */
  onDone: (result: BulkResult) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [sure, setSure] = useState(false);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<BulkResult | null>(null);
  const labels = new Map(items.map((item) => [item.id, item.label]));
  const needle = query.trim().toLowerCase();
  const shown = needle ? items.filter((item) => item.label.toLowerCase().includes(needle)) : items;

  const confirm = async () => {
    setRunning(true);
    const outcome = await runEach(
      items.map((item) => item.id),
      remove,
    );
    setRunning(false);
    setResult(outcome);
    onDone(outcome);
  };

  return (
    <Dialog open onOpenChange={(next) => !next && !running && onClose()}>
      <DialogContent role="alertdialog">
        {result ? (
          <>
            <DialogHeader>
              <DialogTitle>{t("master.bulk.result_title")}</DialogTitle>
              <DialogDescription>
                {t("master.bulk.result_summary", {
                  processed: result.processed.length,
                  skipped: result.skipped.length,
                })}
              </DialogDescription>
            </DialogHeader>
            {result.skipped.length ? (
              <ul
                aria-label={t("master.bulk.skipped_list")}
                className="max-h-60 overflow-y-auto rounded-md border border-border text-sm"
              >
                {result.skipped.map((skip) => (
                  <li key={skip.id} className="border-b border-border px-3 py-2 last:border-0">
                    <span className="font-medium text-foreground">{labels.get(skip.id)}</span>
                    <span className="block text-xs text-destructive">{skip.message}</span>
                  </li>
                ))}
              </ul>
            ) : null}
            <DialogFooter>
              <Button onClick={onClose}>{t("common.actions.close")}</Button>
            </DialogFooter>
          </>
        ) : (
          <>
            <DialogHeader>
              <DialogTitle>{t("master.bulk.title", { total: items.length })}</DialogTitle>
              <DialogDescription>{t("master.bulk.description")}</DialogDescription>
            </DialogHeader>
            <Input
              type="search"
              aria-label={t("master.bulk.search")}
              placeholder={t("master.bulk.search")}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
            <ul
              aria-label={t("master.bulk.selected_list")}
              className="max-h-60 overflow-y-auto rounded-md border border-border text-sm"
            >
              {shown.map((item) => (
                <li key={item.id} className="border-b border-border px-3 py-2 last:border-0">
                  {item.label}
                </li>
              ))}
            </ul>
            <div className="flex items-center gap-2">
              <Checkbox
                id="master-bulk-sure"
                checked={sure}
                disabled={running}
                onCheckedChange={(checked) => setSure(checked)}
              />
              <Label htmlFor="master-bulk-sure">
                {t("master.bulk.confirm_check", { total: items.length })}
              </Label>
            </div>
            <DialogFooter>
              <Button variant="outline" onClick={onClose} disabled={running}>
                {t("common.actions.cancel")}
              </Button>
              <Button
                variant="destructive"
                disabled={!sure || running}
                onClick={() => void confirm()}
              >
                {running ? t("master.bulk.running") : t("master.bulk.confirm")}
              </Button>
            </DialogFooter>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
