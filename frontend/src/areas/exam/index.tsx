// Area `/exam` (siswa). Hanya memakai `layouts/exam` dan `shared/ui` agar chunk tetap kecil (FE §4).
// Alur FE §11.1 (Q-133 a): daftar → konfirmasi + token → halaman pengerjaan (F1-13.2).
import { useTranslation } from "react-i18next";
import { Route, Routes } from "react-router";

import { NotFoundPage, UnderConstruction } from "@/areas/public/StatusPages";
import ConfirmPage from "@/features/student-exams/pages/ConfirmPage";
import ExamListPage from "@/features/student-exams/pages/ExamListPage";
import { ExamLayout } from "@/layouts/exam/ExamLayout";

export default function ExamArea({ title, timeZone }: { title: string; timeZone?: string }) {
  const { t } = useTranslation();
  return (
    <Routes>
      <Route element={<ExamLayout title={title || t("common.app.name")} />}>
        <Route index element={<ExamListPage timeZone={timeZone} />} />
        <Route path=":id/konfirmasi" element={<ConfirmPage timeZone={timeZone} />} />
        <Route
          path=":id/kerjakan"
          element={<UnderConstruction titleKey="student_exams.work.title" />}
        />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
