// Area `/exam` (siswa). Hanya memakai `layouts/exam` dan `shared/ui` agar chunk tetap kecil (FE §4).
// Alur FE §11.1 (Q-133 a, Q-149 a): daftar → konfirmasi + token → halaman pengerjaan → hasil. Halaman
// pengerjaan punya shell sendiri; Markdown dan KaTeX dimuat terpisah.
import { useTranslation } from "react-i18next";
import { Route, Routes } from "react-router";

import { NotFoundPage } from "@/areas/public/StatusPages";
import { ProctorNotices } from "@/features/student-exams/proctor/ProctorNotices";
import ConfirmPage from "@/features/student-exams/pages/ConfirmPage";
import ExamListPage from "@/features/student-exams/pages/ExamListPage";
import ResultPage from "@/features/student-exams/pages/ResultPage";
import WorkPage from "@/features/student-exams/pages/WorkPage";
import { ExamLayout } from "@/layouts/exam/ExamLayout";

export default function ExamArea({ title, timeZone }: { title: string; timeZone?: string }) {
  const { t } = useTranslation();
  const name = title || t("common.app.name");
  return (
    <ProctorNotices timeZone={timeZone}>
      <Routes>
        <Route path=":id/kerjakan" element={<WorkPage title={name} timeZone={timeZone} />} />
        <Route element={<ExamLayout title={name} />}>
          <Route index element={<ExamListPage timeZone={timeZone} />} />
          <Route path=":id/konfirmasi" element={<ConfirmPage timeZone={timeZone} />} />
          <Route path=":id/hasil" element={<ResultPage />} />
          <Route path="*" element={<NotFoundPage />} />
        </Route>
      </Routes>
    </ProctorNotices>
  );
}
