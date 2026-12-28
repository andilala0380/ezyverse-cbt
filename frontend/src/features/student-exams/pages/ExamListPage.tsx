// Dashboard siswa `/exam` (PRD STU-01; Q-133 a): tab Akan Datang/Tersedia (bawaan), Berlangsung,
// Selesai, Semua, masing-masing dengan jumlah; waktu memakai jam server (FE §11.2).
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { serverNow } from "@/shared/lib/server-clock";
import { Button } from "@/shared/ui/button";
import { Skeleton } from "@/shared/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/shared/ui/tabs";

import { ExamCard } from "../components/ExamCard";
import { useStudentExams, useTidyLocalExams } from "../queries";
import { inTab, TABS, type Tab } from "../tabs";

/** Ujian yang sudah dibuka sendiri untuk menyelesaikan submit; sekali per pemuatan aplikasi. */
const resumed = new Set<string>();

export default function ExamListPage({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>("available");
  const query = useStudentExams();
  const navigate = useNavigate();
  // Submit yang tertunda sebelum halaman dimuat ulang diselesaikan di halaman pengerjaan (Q-150 a).
  const queued = useTidyLocalExams(query);
  useEffect(() => {
    if (queued === null || resumed.has(queued)) return;
    resumed.add(queued);
    void navigate(`/exam/${queued}/kerjakan`, { replace: true });
  }, [queued, navigate]);

  if (query.isPending) {
    return (
      <div aria-busy className="flex flex-col gap-3">
        <Skeleton className="h-8 w-80" />
        <Skeleton className="h-40 w-full" />
      </div>
    );
  }
  if (query.isError) {
    return (
      <div role="alert" className="flex flex-col items-start gap-3">
        <p className="text-destructive">{errorMessage(query.error)}</p>
        <Button variant="outline" onClick={() => void query.refetch()}>
          {t("student_exams.list.retry")}
        </Button>
      </div>
    );
  }

  const now = serverNow(query.data.offset);
  const exams = query.data.items;
  return (
    <section className="flex flex-col gap-4">
      <h1 className="text-title-sm font-semibold text-foreground">
        {t("student_exams.list.title")}
      </h1>
      <Tabs value={tab} onValueChange={(value) => setTab(value as Tab)}>
        <TabsList className="h-auto flex-wrap">
          {TABS.map((key) => (
            <TabsTrigger key={key} value={key}>
              {t(`student_exams.tabs.${key}`)} (
              {exams.filter((exam) => inTab(exam, key, now)).length})
            </TabsTrigger>
          ))}
        </TabsList>
        {TABS.map((key) => {
          const items = exams.filter((exam) => inTab(exam, key, now));
          return (
            <TabsContent key={key} value={key} className="flex flex-col gap-3">
              {items.length === 0 ? (
                <p className="py-8 text-center text-muted-foreground">
                  {t(`student_exams.empty.${key}`)}
                </p>
              ) : (
                items.map((exam) => (
                  <ExamCard key={exam.id} exam={exam} now={now} timeZone={timeZone} />
                ))
              )}
            </TabsContent>
          );
        })}
      </Tabs>
    </section>
  );
}
