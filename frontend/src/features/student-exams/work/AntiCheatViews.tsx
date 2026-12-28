// Tampilan anti-cheat halaman pengerjaan (PRD AC-01, AC-04; FE §11.5; Q-152 a).
import type { ReactNode } from "react";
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

import type { Warning } from "./use-anticheat";

/** Peringatan merah; hanya ditutup lewat *Kembali*, yang juga memulihkan layar penuh. */
export function ViolationDialog({ warning, onBack }: { warning: Warning; onBack: () => void }) {
  const { t } = useTranslation();
  const { type, strikes } = warning;
  return (
    <Dialog open>
      <DialogContent
        role="alertdialog"
        showCloseButton={false}
        className="border-t-4 border-destructive"
      >
        <DialogHeader>
          <DialogTitle className="text-destructive">
            {t("student_exams.violation.title")}
          </DialogTitle>
          <DialogDescription>{t(`student_exams.violation.type.${type}`)}</DialogDescription>
        </DialogHeader>
        <p role="status" className="font-semibold">
          {strikes
            ? t("student_exams.violation.count", { count: strikes.count, limit: strikes.limit })
            : t("student_exams.violation.recorded")}
        </p>
        <p className="text-muted-foreground">{t("student_exams.violation.consequence")}</p>
        <DialogFooter>
          <Button variant="destructive" onClick={onBack}>
            {t("student_exams.violation.back")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Browser hanya mengizinkan layar penuh lewat klik, misalnya setelah halaman dimuat ulang. */
export function ResumeGate({
  title,
  onResume,
  children,
}: {
  title: string;
  onResume: () => void;
  /** Sisa waktu, yang tetap berjalan. */
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <main className="flex min-h-svh flex-col items-center justify-center gap-4 bg-background p-4 text-center text-foreground">
      <h1 className="text-title-sm font-semibold">{title}</h1>
      {children}
      <p className="max-w-md">{t("student_exams.resume.description")}</p>
      <Button className="h-10 px-4" onClick={onResume}>
        {t("student_exams.resume.action")}
      </Button>
    </main>
  );
}

export function SpoofedNotice({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t border-warning bg-warning/15 px-4 py-2">
      <p role="alert" className="text-sm">
        <strong>{t("student_exams.spoofed.title")}</strong> {t("student_exams.spoofed.description")}
      </p>
      <Button variant="outline" onClick={onClose}>
        {t("student_exams.spoofed.close")}
      </Button>
    </div>
  );
}
