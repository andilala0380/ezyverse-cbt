// Area `/admin` (staf sekolah) dengan shell TailAdmin (FE §4, §5). Halaman berat di-lazy.
import { lazy, Suspense } from "react";
import { useTranslation } from "react-i18next";
import { Route, Routes } from "react-router";

import { Loading } from "@/app/guards/Loading";
import { RequirePermission } from "@/app/guards/RequirePermission";
import { NotFoundPage, UnderConstruction } from "@/areas/public/StatusPages";
import { NotificationBell } from "@/features/notices/NotificationBell";
import { StaffNotices } from "@/features/notices/StaffNotices";
import { AppLayout } from "@/layouts/tailadmin/AppLayout";
import type { NavItem } from "@/layouts/tailadmin/nav";
import "@/shared/i18n/staff";
import {
  FileTextIcon,
  KeyIcon,
  LayoutGridIcon,
  SlidersIcon,
  TableIcon,
  UserCircleIcon,
} from "@/shared/ui/icons";

const AccessControlPage = lazy(() => import("@/features/access-control/pages/AccessControlPage"));
const MasterDataPage = lazy(() => import("@/features/master/pages/MasterDataPage"));
const StudentsPage = lazy(() => import("@/features/students/pages/StudentsPage"));
const StaffPage = lazy(() => import("@/features/staff/pages/StaffPage"));
const PackagesPage = lazy(() => import("@/features/question-bank/pages/PackagesPage"));
const PackagePage = lazy(() => import("@/features/question-bank/pages/PackagePage"));
const QuestionPage = lazy(() => import("@/features/question-bank/pages/QuestionPage"));
const ExamsPage = lazy(() => import("@/features/exams/pages/ExamsPage"));
const MonitoringPage = lazy(() => import("@/features/monitoring/pages/MonitoringPage"));
const ViolationsPage = lazy(() => import("@/features/violations/pages/ViolationsPage"));
const SettingsPage = lazy(() => import("@/features/settings/pages/SettingsPage"));
const ExamFormPage = lazy(() => import("@/features/exams/pages/ExamFormPage"));

/** Kontrol Akses (FE §9): kelola dengan `access:manage`, tinjauan juga dengan `access:review`. */
const ACCESS_PERMS = ["access:manage", "access:review"] as const;

/** Data Master dan Siswa (PRD 6.3): lihat dengan `master:view`, ubah dengan `master:manage` di halaman. */
const MASTER_PERM = "master:view";

/** Guru & Staf (Q-109): lihat dengan `users:view`, ubah dengan `users:manage` di halaman. */
const STAFF_PERM = "users:view";

/** Ujian (PRD 6.5, Q-139): lihat dengan `exams:view`; buat dengan `exams:create`. */
const EXAMS_PERM = "exams:view";
const EXAMS_CREATE_PERM = "exams:create";

/** Live Monitoring (PRD PRC-01, ADR-0025). */
const MONITOR_PERM = "exams:monitor";

/** Laporan Pelanggaran (PRD AUD-01, Q-176); ekspornya `exports:create`, diatur di halaman. */
const VIOLATIONS_PERM = "violations:view";

/** Pengaturan (PRD SET-02, Q-172): lihat dengan `settings:view`, izin mengubah diatur di halaman. */
const SETTINGS_PERM = "settings:view";

/** Bank soal (PRD 6.4, Q-154): lihat dengan `questions:view`; tindakan lain diatur di halaman. */
const QUESTIONS_PERM = "questions:view";
const QUESTION_PATHS = [
  "question-packages/:id/questions/new",
  "question-packages/:id/questions/:questionId",
];

const NAV: NavItem[] = [
  { path: "/admin", labelKey: "common.nav.dashboard", icon: <LayoutGridIcon aria-hidden="true" /> },
  {
    path: "/admin/question-packages",
    labelKey: "common.nav.question_bank",
    icon: <FileTextIcon aria-hidden="true" />,
    perm: QUESTIONS_PERM,
  },
  {
    path: "/admin/exams",
    labelKey: "common.nav.exams",
    icon: <FileTextIcon aria-hidden="true" />,
    perm: EXAMS_PERM,
  },
  {
    path: "/admin/master",
    labelKey: "common.nav.master",
    icon: <TableIcon aria-hidden="true" />,
    perm: MASTER_PERM,
  },
  {
    path: "/admin/students",
    labelKey: "common.nav.students",
    icon: <UserCircleIcon aria-hidden="true" />,
    perm: MASTER_PERM,
  },
  {
    path: "/admin/system-users",
    labelKey: "common.nav.staff",
    icon: <UserCircleIcon aria-hidden="true" />,
    perm: STAFF_PERM,
  },
  {
    path: "/admin/access-control",
    labelKey: "common.nav.access_control",
    icon: <KeyIcon aria-hidden="true" />,
    perm: ACCESS_PERMS,
  },
  {
    path: "/admin/settings",
    labelKey: "common.nav.settings",
    icon: <SlidersIcon aria-hidden="true" />,
    perm: SETTINGS_PERM,
  },
];

/** `timeZone`: zona waktu tenant untuk tanggal dan jam (FE §14). */
export default function AdminArea({ title, timeZone }: { title: string; timeZone?: string }) {
  const { t } = useTranslation();
  return (
    <>
      <StaffNotices />
      <Routes>
        <Route
          element={
            <AppLayout
              title={title || t("common.app.name")}
              items={NAV}
              actions={<NotificationBell timeZone={timeZone} />}
            />
          }
        >
          <Route index element={<UnderConstruction titleKey="common.pages.admin_home" />} />
          <Route element={<RequirePermission perm={QUESTIONS_PERM} />}>
            <Route
              path="question-packages"
              element={
                <Suspense fallback={<Loading />}>
                  <PackagesPage timeZone={timeZone} />
                </Suspense>
              }
            />
            <Route
              path="question-packages/:id"
              element={
                <Suspense fallback={<Loading />}>
                  <PackagePage timeZone={timeZone} />
                </Suspense>
              }
            />
            {QUESTION_PATHS.map((path) => (
              <Route
                key={path}
                path={path}
                element={
                  <Suspense fallback={<Loading />}>
                    <QuestionPage />
                  </Suspense>
                }
              />
            ))}
          </Route>
          <Route element={<RequirePermission perm={EXAMS_PERM} />}>
            <Route
              path="exams"
              element={
                <Suspense fallback={<Loading />}>
                  <ExamsPage />
                </Suspense>
              }
            />
            <Route element={<RequirePermission perm={EXAMS_CREATE_PERM} />}>
              <Route
                path="exams/new"
                element={
                  <Suspense fallback={<Loading />}>
                    <ExamFormPage timeZone={timeZone} />
                  </Suspense>
                }
              />
            </Route>
            <Route
              path="exams/:id"
              element={
                <Suspense fallback={<Loading />}>
                  <ExamFormPage timeZone={timeZone} />
                </Suspense>
              }
            />
          </Route>
          <Route element={<RequirePermission perm={MONITOR_PERM} />}>
            <Route
              path="exams/:id/monitoring"
              element={
                <Suspense fallback={<Loading />}>
                  <MonitoringPage timeZone={timeZone} />
                </Suspense>
              }
            />
          </Route>
          <Route element={<RequirePermission perm={VIOLATIONS_PERM} />}>
            <Route
              path="exams/:id/violations"
              element={
                <Suspense fallback={<Loading />}>
                  <ViolationsPage timeZone={timeZone} />
                </Suspense>
              }
            />
          </Route>
          <Route element={<RequirePermission perm={MASTER_PERM} />}>
            <Route
              path="master"
              element={
                <Suspense fallback={<Loading />}>
                  <MasterDataPage />
                </Suspense>
              }
            />
            <Route
              path="students"
              element={
                <Suspense fallback={<Loading />}>
                  <StudentsPage />
                </Suspense>
              }
            />
          </Route>
          <Route element={<RequirePermission perm={STAFF_PERM} />}>
            <Route
              path="system-users"
              element={
                <Suspense fallback={<Loading />}>
                  <StaffPage />
                </Suspense>
              }
            />
          </Route>
          <Route element={<RequirePermission perm={ACCESS_PERMS} />}>
            <Route
              path="access-control"
              element={
                <Suspense fallback={<Loading />}>
                  <AccessControlPage timeZone={timeZone} />
                </Suspense>
              }
            />
          </Route>
          <Route element={<RequirePermission perm={SETTINGS_PERM} />}>
            <Route
              path="settings"
              element={
                <Suspense fallback={<Loading />}>
                  <SettingsPage />
                </Suspense>
              }
            />
          </Route>
          <Route path="*" element={<NotFoundPage />} />
        </Route>
      </Routes>
    </>
  );
}
