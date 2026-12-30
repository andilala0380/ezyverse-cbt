// Dialog dari pengawas untuk siswa (PRD STU-11; FE §15, §16; Q-169 a).
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { playChime } from "@/shared/lib/chime";
import { formatTime } from "@/shared/lib/datetime";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

import type { ProctorWarning } from "./events";

/** Bunyi yang sama dengan v1.6: dua kali dua nada. */
const CHIMES = 2;

/** Teguran diumumkan segera, juga saat teguran berikutnya menggantikannya (FE §15). */
const LIVE = "assertive";

/** Hanya *Saya Mengerti* yang menutupnya, bukan `Esc` atau klik di luar (FE §15). */
export function ProctorWarningModal({
  warning,
  waiting,
  timeZone,
  onAcknowledge,
}: {
  warning: ProctorWarning;
  /** Jumlah teguran lain sesudah ini. */
  waiting: number;
  timeZone?: string;
  onAcknowledge: () => void;
}) {
  const { t, i18n } = useTranslation();
  const popup = useRef<HTMLDivElement>(null);
  useEffect(() => playChime(CHIMES), []);
  return (
    <Dialog open>
      {/* Fokus awal di dialog, bukan di tombolnya: spasi atau Enter siswa yang sedang mengetik tidak boleh
          mengonfirmasi teguran yang belum dibaca. */}
      <DialogContent
        ref={popup}
        initialFocus={popup}
        role="alertdialog"
        showCloseButton={false}
        className="border-t-4 border-warning"
      >
        <DialogHeader>
          <DialogTitle>{t("student_exams.proctor.warning.title")}</DialogTitle>
          <p className="text-muted-foreground">
            {t("student_exams.proctor.warning.sent_at", {
              time: formatTime(warning.sent_at, timeZone, i18n.language),
            })}
            {waiting > 0
              ? ` · ${t("student_exams.proctor.warning.waiting", { total: waiting })}`
              : null}
          </p>
        </DialogHeader>
        <DialogDescription
          aria-live={LIVE}
          className="text-base break-words whitespace-pre-line text-foreground"
        >
          {warning.message}
        </DialogDescription>
        <DialogFooter>
          <Button className="h-10 px-4" onClick={onAcknowledge}>
            {t("student_exams.proctor.warning.acknowledge")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Ujian dikumpulkan pengawas, atau sistem bila `timeOver`; halaman hasil sudah terbuka di belakangnya. */
export function CollectedDialog({
  title,
  timeOver,
  onClose,
}: {
  title?: string;
  timeOver: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  useEffect(() => playChime(CHIMES), []);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent role="alertdialog" showCloseButton={false}>
        <DialogHeader>
          <DialogTitle>
            {timeOver
              ? t("student_exams.proctor.collected.time_over_title")
              : t("student_exams.proctor.collected.title")}
          </DialogTitle>
          {title ? <p className="font-semibold">{title}</p> : null}
          <DialogDescription>
            {timeOver
              ? t("student_exams.proctor.collected.time_over_description")
              : t("student_exams.proctor.collected.description")}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button onClick={onClose}>{t("student_exams.proctor.collected.close")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Blokir dibuka atau ujian dibuka kembali: siswa melanjutkan tanpa token (Q-169 a). */
export function ResumeDialog({
  kind,
  title,
  onResume,
  onClose,
}: {
  kind: "unblocked" | "reopened";
  title?: string;
  onResume: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent role="alertdialog" showCloseButton={false}>
        <DialogHeader>
          <DialogTitle>{t(`student_exams.proctor.${kind}`)}</DialogTitle>
          {title ? <p className="font-semibold">{title}</p> : null}
          <DialogDescription>{t("student_exams.resume.description")}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {t("student_exams.proctor.later")}
          </Button>
          <Button onClick={onResume}>{t("student_exams.resume.action")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
