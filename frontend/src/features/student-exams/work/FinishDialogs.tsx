// Dialog *Selesai* (syarat sama dengan v1.6, Q-149 a) dan dialog waktu habis yang mengumpulkan sendiri.
import { useEffect, useEffectEvent, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

import { RETRY_MS } from "./answer-saver";
import type { FinishResult } from "./use-finish";

export function FinishDialog({
  open,
  empty,
  doubtful,
  finish,
  onClose,
}: {
  open: boolean;
  /** Jumlah soal yang belum dijawab dan yang ditandai ragu-ragu. */
  empty: number;
  doubtful: number;
  finish: () => Promise<FinishResult>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const blocked = empty > 0 || doubtful > 0;

  async function confirm() {
    setPending(true);
    setError(null);
    const result = await finish();
    setPending(false);
    if (result.kind === "unsent") setError(t("student_exams.finish.unsent"));
    if (result.kind === "failed") setError(result.message);
    if (result.kind === "closed") setError(t("student_exams.finish.closed"));
  }

  return (
    <ConfirmDialog
      open={open}
      title={t("student_exams.finish.title")}
      description={t(
        blocked ? "student_exams.finish.incomplete" : "student_exams.finish.description",
      )}
      confirmLabel={t(pending ? "student_exams.finish.sending" : "student_exams.finish.confirm")}
      pending={pending}
      blocked={blocked}
      error={error}
      onConfirm={() => void confirm()}
      onCancel={() => {
        setError(null);
        onClose();
      }}
    >
      {blocked ? (
        <ul className="list-disc space-y-1 pl-5">
          {empty > 0 ? <li>{t("student_exams.finish.empty", { total: empty })}</li> : null}
          {doubtful > 0 ? <li>{t("student_exams.finish.doubtful", { total: doubtful })}</li> : null}
        </ul>
      ) : null}
    </ConfirmDialog>
  );
}

/** Waktu habis: tidak dapat ditutup, dan mencoba lagi tiap 10 detik sampai server menjawab. */
export function TimeUpDialog({
  finish,
  onLeave,
}: {
  finish: () => Promise<FinishResult>;
  onLeave: () => void;
}) {
  const { t } = useTranslation();
  const [result, setResult] = useState<FinishResult | null>(null);
  const attempt = useEffectEvent(finish);

  useEffect(() => {
    let open = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const run = async () => {
      const next = await attempt();
      if (!open) return;
      setResult(next);
      if (next.kind === "unsent" || next.kind === "failed") timer = setTimeout(run, RETRY_MS);
    };
    void run();
    return () => {
      open = false;
      clearTimeout(timer);
    };
  }, []);

  const closed = result?.kind === "closed";
  const retrying = result?.kind === "unsent" || result?.kind === "failed";
  return (
    <Dialog open>
      <DialogContent role="alertdialog" showCloseButton={false}>
        <DialogHeader>
          <DialogTitle>{t("student_exams.finish.time_up")}</DialogTitle>
          <DialogDescription>
            {t(closed ? "student_exams.finish.closed" : "student_exams.finish.time_up_sending")}
          </DialogDescription>
        </DialogHeader>
        {retrying ? (
          <p role="alert" className="text-sm text-destructive">
            {t("student_exams.finish.retrying")}
          </p>
        ) : null}
        {closed ? (
          <DialogFooter>
            <Button onClick={onLeave}>{t("student_exams.confirm.back")}</Button>
          </DialogFooter>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
