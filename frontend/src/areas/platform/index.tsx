// Area `/platform` (tim platform), hanya terdaftar di host konsol platform (FE §4).
import { lazy, Suspense } from "react";
import { useTranslation } from "react-i18next";
import { Navigate, Route, Routes } from "react-router";

import { Loading } from "@/app/guards/Loading";
import { NotFoundPage } from "@/areas/public/StatusPages";
import { AppLayout } from "@/layouts/tailadmin/AppLayout";
import type { NavItem } from "@/layouts/tailadmin/nav";
import "@/shared/i18n/staff";
import { LayoutGridIcon } from "@/shared/ui/icons";

const TenantsPage = lazy(() => import("@/features/tenants/pages/TenantsPage"));

// Tanpa `perm`: pengguna platform tidak memiliki izin katalog; peran platform diperiksa server
// (Q-100, Q-105).
const NAV: NavItem[] = [
  {
    path: "/platform/tenants",
    labelKey: "common.nav.tenants",
    icon: <LayoutGridIcon aria-hidden="true" />,
  },
];

export default function PlatformArea() {
  const { t } = useTranslation();
  return (
    <Routes>
      <Route element={<AppLayout title={t("common.pages.platform_home")} items={NAV} />}>
        <Route index element={<Navigate to="tenants" replace />} />
        <Route
          path="tenants"
          element={
            <Suspense fallback={<Loading />}>
              <TenantsPage />
            </Suspense>
          }
        />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
