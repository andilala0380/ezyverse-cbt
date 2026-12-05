// Area `/exam` (siswa). Hanya memakai `layouts/exam` dan `shared/ui` agar chunk tetap kecil (FE §4).
import { useTranslation } from "react-i18next";
import { Route, Routes } from "react-router";

import { NotFoundPage, UnderConstruction } from "@/areas/public/StatusPages";
import { ExamLayout } from "@/layouts/exam/ExamLayout";

export default function ExamArea({ title }: { title: string }) {
  const { t } = useTranslation();
  return (
    <Routes>
      <Route element={<ExamLayout title={title || t("common.app.name")} />}>
        <Route index element={<UnderConstruction titleKey="common.pages.exam_home" />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
