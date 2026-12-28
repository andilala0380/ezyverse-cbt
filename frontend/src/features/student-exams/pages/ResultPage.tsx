// Hasil ujian `/exam/:id/hasil` (PRD STU-12; Q-149 a): nilai hanya tampil bila server mengirimnya di
// daftar ujian, sehingga halaman ini dapat dimuat ulang.
import { useTranslation } from "react-i18next";
import { Link, Navigate, useParams } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { cn } from "@/shared/lib/cn";
import { Button, buttonVariants } from "@/shared/ui/button";
import { Skeleton } from "@/shared/ui/skeleton";

import { useStudentExams, useTidyLocalExams } from "../queries";
import { formatScore } from "../score";

export default function ResultPage() {
  const { t, i18n } = useTranslation();
  const { id = "" } = useParams();
  const exams = useStudentExams();
  // Halaman pengerjaan yang dimuat ulang tepat setelah submit diterima belum sempat menghapusnya.
  useTidyLocalExams(exams);

  if (exams.isPending) return <Skeleton aria-busy className="h-64 w-full" />;
  if (exams.isError) {
    return (
      <section role="alert" className="flex flex-col items-start gap-3">
        <p className="text-destructive">{errorMessage(exams.error)}</p>
        <Button variant="outline" onClick={() => void exams.refetch()}>
          {t("student_exams.list.retry")}
        </Button>
      </section>
    );
  }
  const exam = exams.data.items.find((item) => item.id === id);
  if (exam?.status !== "selesai") {
    // Daftar lama di cache belum memuat status terbaru: tunggu isi barunya sebelum memutuskan.
    if (exams.isFetching) return <Skeleton aria-busy className="h-64 w-full" />;
    return <Navigate to="/exam" replace />;
  }

  const score = exam.final_score ?? null;
  return (
    <section className="mx-auto flex w-full max-w-lg flex-col items-center gap-4 rounded-lg border border-border bg-card p-6 text-center">
      <h1 className="text-title-sm font-semibold">{exam.title}</h1>
      <p>{t("student_exams.result.submitted")}</p>
      {score === null ? (
        <p className="text-muted-foreground">{t("student_exams.result.hidden")}</p>
      ) : (
        <div className="flex flex-col gap-1">
          <p className="text-sm text-muted-foreground">{t("student_exams.result.score")}</p>
          <p className="text-4xl font-bold tabular-nums">{formatScore(score, i18n.language)}</p>
          <p className="text-sm text-muted-foreground">{t("student_exams.result.may_change")}</p>
        </div>
      )}
      <Link to="/exam" className={cn(buttonVariants({ variant: "outline" }))}>
        {t("student_exams.confirm.back")}
      </Link>
    </section>
  );
}
