// Konfirmasi ujian `/exam/:id/konfirmasi` (PRD STU-02; Q-133 a): ringkasan, isian token monospace,
// tata tertib, dan centang persetujuan sebelum `POST …/start`. Galat tampil di bawah isian token.
import { useEffect, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useParams } from "react-router";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { cn } from "@/shared/lib/cn";
import { formatDateTime } from "@/shared/lib/datetime";
import { enterFullscreen } from "@/shared/lib/screen";
import { Button, buttonVariants } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { describedBy } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { Skeleton } from "@/shared/ui/skeleton";

import { useStartExam, useStudentExams } from "../queries";

const RULES = ["fullscreen", "violations", "blocked", "timer", "autosave"] as const;
const TOKEN_LENGTH = 6;
const TOKEN_ID = "exam-token";
const NUMERIC = "numeric";

/**
 * Hitung mundur `Retry-After` (detik, relatif terhadap jam perangkat): `arm(seconds)` dipanggil dari
 * penanganan galat, lalu sisa detik diperbarui tiap detik sampai nol.
 */
function useCountdown() {
  const [state, setState] = useState<{ until: number; now: number } | null>(null);
  useEffect(() => {
    if (state === null || state.now >= state.until) return;
    const timer = setTimeout(
      () => setState((s) => (s === null ? s : { ...s, now: Date.now() })),
      1_000,
    );
    return () => clearTimeout(timer);
  }, [state]);
  const arm = (seconds: number) => {
    const now = Date.now();
    setState({ until: now + seconds * 1_000, now });
  };
  const left = state === null ? 0 : Math.max(0, Math.ceil((state.until - state.now) / 1_000));
  return { left, arm };
}

export default function ConfirmPage({ timeZone }: { timeZone?: string }) {
  const { t, i18n } = useTranslation();
  const { id = "" } = useParams();
  const navigate = useNavigate();
  const exams = useStudentExams();
  const start = useStartExam(id);
  const [token, setToken] = useState("");
  const [agreed, setAgreed] = useState(false);
  const { left: wait, arm } = useCountdown();

  if (exams.isPending) {
    return <Skeleton aria-busy className="h-64 w-full" />;
  }
  const exam = exams.data?.items.find((item) => item.id === id);
  const back = (
    <Link to="/exam" className={cn(buttonVariants({ variant: "outline" }), "self-start")}>
      {t("student_exams.confirm.back")}
    </Link>
  );
  if (exams.isError || !exam) {
    return (
      <section role="alert" className="flex flex-col items-start gap-3">
        <p>{exams.isError ? errorMessage(exams.error) : t("student_exams.confirm.not_found")}</p>
        {back}
      </section>
    );
  }

  const error = start.error instanceof ApiError ? start.error : null;
  const closed =
    error !== null && (error.code === "exam_not_open" || error.code === "invalid_transition");
  const canSubmit =
    token.length === TOKEN_LENGTH && agreed && wait === 0 && !start.isPending && !closed;

  function submit(event: FormEvent) {
    event.preventDefault();
    if (!canSubmit) return;
    start.mutate(token, {
      // Bila browser menolak, halaman pengerjaan memintanya lagi lewat tombol.
      onSuccess: () =>
        void enterFullscreen().then(() => navigate(`/exam/${id}/kerjakan`, { replace: true })),
      onError: (failure) => {
        if (!(failure instanceof ApiError)) return;
        if (failure.code === "token_invalid") setToken("");
        if (failure.code === "token_rate_limited" && failure.retryAfter !== null) {
          arm(failure.retryAfter);
        }
      },
    });
  }

  const at = (iso: string) => formatDateTime(iso, timeZone, i18n.language);
  return (
    <section className="mx-auto flex w-full max-w-2xl flex-col gap-5">
      <header>
        <h1 className="text-title-sm font-semibold text-foreground">{exam.title}</h1>
        <p className="text-sm text-muted-foreground">
          {exam.subject_name} · {exam.exam_type_name} ·{" "}
          {t("student_exams.card.minutes", { total: exam.duration_minutes })} ·{" "}
          {t("student_exams.card.question_count", { total: exam.question_count })}
        </p>
        <p className="text-sm text-muted-foreground">
          {at(exam.starts_at)} – {at(exam.ends_at)}
        </p>
      </header>

      <section aria-labelledby="rules-title" className="rounded-lg border border-border p-4">
        <h2 id="rules-title" className="mb-2 font-semibold">
          {t("student_exams.rules.title")}
        </h2>
        <ol className="list-decimal space-y-1 pl-5 text-sm">
          {RULES.map((rule) => (
            <li key={rule}>{t(`student_exams.rules.${rule}`)}</li>
          ))}
        </ol>
      </section>

      <form onSubmit={submit} className="flex flex-col gap-4" noValidate>
        <div className="flex flex-col gap-2">
          <Label htmlFor={TOKEN_ID}>{t("student_exams.confirm.token")}</Label>
          <Input
            id={TOKEN_ID}
            value={token}
            onChange={(e) => setToken(e.target.value.replace(/\D/g, "").slice(0, TOKEN_LENGTH))}
            inputMode={NUMERIC}
            autoComplete="off"
            spellCheck={false}
            maxLength={TOKEN_LENGTH}
            aria-describedby={describedBy(TOKEN_ID, { error })}
            aria-invalid={error?.code === "token_invalid" || undefined}
            className="w-48 font-mono text-lg tracking-[0.4em]"
          />
          {error ? (
            <p id={`${TOKEN_ID}-error`} role="alert" className="text-sm text-destructive">
              {error.code === "token_rate_limited" && wait > 0
                ? t("student_exams.confirm.rate_limited", { seconds: wait })
                : errorMessage(error)}
            </p>
          ) : null}
        </div>
        <label className="flex items-center gap-2 text-sm">
          <Checkbox checked={agreed} onCheckedChange={setAgreed} />
          {t("student_exams.confirm.agree")}
        </label>
        <div className="flex flex-wrap gap-2">
          <Button type="submit" disabled={!canSubmit}>
            {start.isPending
              ? t("student_exams.confirm.starting")
              : t("student_exams.confirm.start")}
          </Button>
          {back}
        </div>
      </form>
    </section>
  );
}
