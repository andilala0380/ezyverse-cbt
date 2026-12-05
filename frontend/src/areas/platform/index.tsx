// Area `/platform` (tim platform), hanya terdaftar di host konsol platform (FE §4).
import { useTranslation } from "react-i18next";
import { Route, Routes } from "react-router";

import { NotFoundPage, UnderConstruction } from "@/areas/public/StatusPages";
import { AppLayout } from "@/layouts/tailadmin/AppLayout";
import type { NavItem } from "@/layouts/tailadmin/nav";
import { LayoutGridIcon } from "@/shared/ui/icons";

const NAV: NavItem[] = [
  {
    path: "/platform",
    labelKey: "common.nav.dashboard",
    icon: <LayoutGridIcon aria-hidden="true" />,
  },
];

export default function PlatformArea() {
  const { t } = useTranslation();
  return (
    <Routes>
      <Route element={<AppLayout title={t("common.pages.platform_home")} items={NAV} />}>
        <Route index element={<UnderConstruction titleKey="common.pages.platform_home" />} />
        <Route path="*" element={<NotFoundPage />} />
      </Route>
    </Routes>
  );
}
