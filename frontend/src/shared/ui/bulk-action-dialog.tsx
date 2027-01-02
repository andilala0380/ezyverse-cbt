// Dialog aksi massal (PRD MST-10; Q-138, Q-144; FE §17): daftar item terpilih dengan pencarian dan
// jumlah, konfirmasi kedua, lalu aksi per item berurutan di browser. Hasil: `processed` dan
// `skipped` beserta alasan dari server (PRD 9). Menutup dialog ditahan selama aksi berjalan.
import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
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

export type BulkActionTexts = {
  title: string;
  description: string;
  /** Kalimat kotak centang konfirmasi kedua. */
  confirmCheck: string;
  confirm: string;
  resultTitle: string;
  resultSummary: (result: { processed: number; skipped: number }) => string;
};

/** Daftar item terpilih dengan pencarian. */
export function BulkItemList({ items }: { items: readonly BulkItem[] }) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const shown = needle ? items.filter((item) => item.label.toLowerCase().includes(needle)) : items;
  return (
    <>
      <Input
        type="search"
        aria-label={t("common.bulk.search")}
        placeholder={t("common.bulk.search")}
        value={query}
        onChange={(event) => setQuery(event.target.value)}
      />
      <ul
        aria-label={t("common.bulk.selected_list")}
        className="max-h-60 overflow-y-auto rounded-md border border-border text-sm"
      >
        {shown.map((item) => (
          <li key={item.id} className="border-b border-border px-3 py-2 last:border-0">
            {item.label}
          </li>
        ))}
      </ul>
    </>
  );
}

/** Isi dialog selama `useBatches` berjalan atau terhenti di tengah. */
export function BatchProgressView({
  title,
  progress,
  pending,
  interrupted,
  error,
  onRetry,
  onClose,
}: {
  title: string;
  progress: { done: number; total: number };
  pending: boolean;
  /** Keterangan saat terhenti. */
  interrupted: string;
  error: unknown;
  onRetry: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <>
      <DialogHeader>
        <DialogTitle className="pr-6">{title}</DialogTitle>
        <DialogDescription>
          {pending ? t("common.bulk.progress", progress) : interrupted}
        </DialogDescription>
      </DialogHeader>
      {error ? (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(error)}
        </p>
      ) : null}
      <DialogFooter>
        <Button variant="outline" onClick={onClose} disabled={pending}>
          {t("common.actions.close")}
        </Button>
        {pending ? null : <Button onClick={onRetry}>{t("common.actions.retry")}</Button>}
      </DialogFooter>
    </>
  );
}

/** Isi dialog sesudah aksi massal: ringkasan, lalu yang dilewati beserta alasannya (PRD 9). */
export function BulkResultView({
  title,
  summary,
  skipped,
  onClose,
  children,
}: {
  title: string;
  summary: string;
  skipped: readonly { id: string; label: string; message: string }[];
  onClose: () => void;
  /** Keterangan tambahan sebelum daftar yang dilewati. */
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <>
      <DialogHeader>
        <DialogTitle>{title}</DialogTitle>
        <DialogDescription>{summary}</DialogDescription>
      </DialogHeader>
      {children}
      {skipped.length ? (
        <ul
          aria-label={t("common.bulk.skipped_list")}
          className="max-h-60 overflow-y-auto rounded-md border border-border text-sm"
        >
          {skipped.map((skip) => (
            <li key={skip.id} className="border-b border-border px-3 py-2 last:border-0">
              <span className="font-medium text-foreground">{skip.label}</span>
              <span className="block text-xs text-destructive">{skip.message}</span>
            </li>
          ))}
        </ul>
      ) : null}
      <DialogFooter>
        <Button onClick={onClose}>{t("common.actions.close")}</Button>
      </DialogFooter>
    </>
  );
}

export function BulkActionDialog({
  items,
  texts,
  destructive = false,
  run,
  onDone,
  onClose,
}: {
  items: readonly BulkItem[];
  texts: BulkActionTexts;
  destructive?: boolean;
  run: (id: string) => Promise<unknown>;
  /** Dipanggil sekali setelah semua item diproses. */
  onDone: (result: BulkResult) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  // Daftar saat dialog dibuka: pilihan di halaman berubah begitu item selesai diproses.
  const [targets] = useState(items);
  const [sure, setSure] = useState(false);
  const [done, setDone] = useState<number | null>(null);
  const [result, setResult] = useState<BulkResult | null>(null);
  const running = done !== null && result === null;
  const labels = new Map(targets.map((item) => [item.id, item.label]));

  const confirm = async () => {
    setDone(0);
    const outcome = await runEach(
      targets.map((item) => item.id),
      run,
      setDone,
    );
    setResult(outcome);
    onDone(outcome);
  };

  return (
    <Dialog open onOpenChange={(next) => !next && !running && onClose()}>
      <DialogContent role="alertdialog">
        {result ? (
          <BulkResultView
            title={texts.resultTitle}
            summary={texts.resultSummary({
              processed: result.processed.length,
              skipped: result.skipped.length,
            })}
            skipped={result.skipped.map((skip) => ({ ...skip, label: labels.get(skip.id) ?? "" }))}
            onClose={onClose}
          />
        ) : (
          <>
            <DialogHeader>
              <DialogTitle>{texts.title}</DialogTitle>
              <DialogDescription>{texts.description}</DialogDescription>
            </DialogHeader>
            <BulkItemList items={targets} />
            <div className="flex items-center gap-2">
              <Checkbox
                id="bulk-sure"
                checked={sure}
                disabled={running}
                onCheckedChange={(checked) => setSure(checked)}
              />
              <Label htmlFor="bulk-sure">{texts.confirmCheck}</Label>
            </div>
            <p role="status" className="text-sm text-muted-foreground">
              {running ? t("common.bulk.progress", { done, total: targets.length }) : ""}
            </p>
            <DialogFooter>
              <Button variant="outline" onClick={onClose} disabled={running}>
                {t("common.actions.cancel")}
              </Button>
              <Button
                variant={destructive ? "destructive" : "default"}
                disabled={!sure || running}
                onClick={() => void confirm()}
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
