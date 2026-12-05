// Area `/admin` (staf sekolah) dengan shell TailAdmin (FE §4, §5).
import { useTranslation } from "react-i18next";
import { Route, Routes } from "react-router";

import { NotFoundPage, UnderConstruction } from "@/areas/public/StatusPages";
import { AppLayout } from "@/layouts/tailadmin/AppLayout";
import type { NavItem } from "@/layouts/tailadmin/nav";
import { LayoutGridIcon } from "@/shared/ui/icons";

const NAV: NavItem[] = [
  { path: "/admin", labelKey: "common.nav.dashboard", icon: <LayoutGridIcon aria-hidden="true" /> },
];

export default function AdminArea({ title }: { title: string }) {
  const { t } = useTranslation();
  return (
    <Routes>
      <Route element={<AppLayout title={title || t("common.app.name")} items={NAV} />}>
        <Route index element={<UnderConstruction titleKey="common.pages.admin_home" />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
