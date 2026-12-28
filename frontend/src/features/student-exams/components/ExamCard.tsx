// Kartu ujian siswa (PRD STU-01; Q-133 a): ringkasan, jendela dalam zona waktu tenant, lencana status,
// nilai (STU-12) dan token monospace bila server mengirimnya, dan satu tombol sesuai status dan jendela.
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { cn } from "@/shared/lib/cn";
import { formatDateTime } from "@/shared/lib/datetime";
import { Badge } from "@/shared/ui/badge";
import { Button, buttonVariants } from "@/shared/ui/button";

import type { StudentExam } from "../api";
import { formatScore } from "../score";
import { actionOf, isMissed } from "../tabs";

const STATUS_VARIANT = {
  terjadwal: "outline",
  berlangsung: "default",
  diblokir: "destructive",
  selesai: "secondary",
} as const;

export function ExamCard({
  exam,
  now,
  timeZone,
}: {
  exam: StudentExam;
  now: number;
  timeZone?: string;
}) {
  const { t, i18n } = useTranslation();
  const at = (iso: string) => formatDateTime(iso, timeZone, i18n.language);
  const action = actionOf(exam, now);
  const missed = isMissed(exam, now);
  const variant =
    STATUS_VARIANT[exam.status as keyof typeof STATUS_VARIANT] ?? STATUS_VARIANT.terjadwal;
  return (
    <article
      aria-labelledby={`exam-${exam.id}`}
      className="flex flex-col gap-3 rounded-lg border border-border bg-card p-4"
    >
      <header className="flex flex-wrap items-start justify-between gap-2">
        <div>
          <h2 id={`exam-${exam.id}`} className="font-semibold text-foreground">
            {exam.title}
          </h2>
          <p className="text-sm text-muted-foreground">
            {exam.subject_name} · {exam.exam_type_name}
          </p>
        </div>
        <Badge variant={missed ? "outline" : variant}>
          {missed
            ? t("student_exams.status.missed")
            : t(`student_exams.status.${exam.status}`, { defaultValue: exam.status })}
        </Badge>
      </header>
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sm">
        <dt className="text-muted-foreground">{t("student_exams.card.window")}</dt>
        <dd>
          {at(exam.starts_at)} – {at(exam.ends_at)}
        </dd>
        <dt className="text-muted-foreground">{t("student_exams.card.session")}</dt>
        <dd>{exam.session_slot_name}</dd>
        <dt className="text-muted-foreground">{t("student_exams.card.duration")}</dt>
        <dd>{t("student_exams.card.minutes", { total: exam.duration_minutes })}</dd>
        <dt className="text-muted-foreground">{t("student_exams.card.questions")}</dt>
        <dd>{t("student_exams.card.question_count", { total: exam.question_count })}</dd>
        {typeof exam.final_score === "number" ? (
          <>
            <dt className="text-muted-foreground">{t("student_exams.result.score")}</dt>
            <dd className="font-semibold">{formatScore(exam.final_score, i18n.language)}</dd>
          </>
        ) : null}
        {exam.token ? (
          <>
            <dt className="text-muted-foreground">{t("student_exams.card.token")}</dt>
            <dd className="font-mono text-base font-semibold tracking-widest">{exam.token}</dd>
          </>
        ) : null}
      </dl>
      {action === "start" || action === "resume" ? (
        <Link to={`/exam/${exam.id}/konfirmasi`} className={cn(buttonVariants(), "self-start")}>
          {t(`student_exams.card.${action}`)}
        </Link>
      ) : null}
      {action === "not_open" ? (
        <Button disabled className="self-start">
          {t("student_exams.card.opens_at", { time: at(exam.starts_at) })}
        </Button>
      ) : null}
    </article>
  );
}
