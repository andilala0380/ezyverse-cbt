// Dialog *Selesai* (syarat sama dengan v1.6, Q-149 a) dan dialog pengumpulan otomatis: waktu habis, atau
// submit yang menunggu koneksi (Q-150 a).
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

/** Tidak dapat ditutup: mencoba lagi tiap 10 detik dan saat koneksi pulih, sampai server menjawab. */
export function AutoFinishDialog({
  timeUp,
  finish,
  onLeave,
}: {
  /** Waktu habis; selain itu siswa sudah menekan *Selesai* dan submit menunggu koneksi. */
  timeUp: boolean;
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
      clearTimeout(timer);
      const next = await attempt();
      if (!open) return;
      setResult(next);
      clearTimeout(timer);
      if (next.kind === "waiting" || next.kind === "failed") timer = setTimeout(run, RETRY_MS);
    };
    const online = () => void run();
    void run();
    window.addEventListener("online", online);
    return () => {
      open = false;
      clearTimeout(timer);
      window.removeEventListener("online", online);
    };
  }, []);

  const closed = result?.kind === "closed";
  const retrying = result?.kind === "waiting" || result?.kind === "failed";
  return (
    <Dialog open>
      <DialogContent role="alertdialog" showCloseButton={false}>
        <DialogHeader>
          <DialogTitle>
            {t(timeUp ? "student_exams.finish.time_up" : "student_exams.finish.queued")}
          </DialogTitle>
          <DialogDescription>
            {closed
              ? t("student_exams.finish.closed")
              : t(
                  timeUp
                    ? "student_exams.finish.time_up_sending"
                    : "student_exams.finish.queued_sending",
                )}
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
