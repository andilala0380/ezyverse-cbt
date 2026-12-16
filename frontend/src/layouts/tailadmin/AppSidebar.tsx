// Sidebar TailAdmin (diadaptasi dari `components/layout/app-layout/sidebar` TailAdmin React 2.5.1,
// MIT, lihat LICENSE.md): tanpa submenu dan widget demo.
import { useTranslation } from "react-i18next";
import { Link, useLocation } from "react-router";

import { useCan } from "@/shared/lib/authz";
import { cn } from "@/shared/lib/cn";
import { HorizontalDotsIcon } from "@/shared/ui/icons";
import {
  Sidebar,
  SidebarContent,
  SidebarGroup,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuItem,
  useSidebar,
} from "@/shared/ui/sidebar";

import type { NavItem } from "./nav";

function NavLink({ item, showContent }: { item: NavItem; showContent: boolean }) {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const allowed = useCan(item.perm ?? "");
  if (item.perm && !allowed) return null;
  const active = pathname === item.path || pathname.startsWith(`${item.path}/`);
  return (
    <SidebarMenuItem>
      <Link
        to={item.path}
        aria-current={active ? "page" : undefined}
        className={cn("group menu-item", active ? "menu-item-active" : "menu-item-inactive")}
      >
        <span className={active ? "menu-item-icon-active" : "menu-item-icon-inactive"}>
          {item.icon}
        </span>
        {showContent ? (
          <span>{t(item.labelKey)}</span>
        ) : (
          <span className="sr-only">{t(item.labelKey)}</span>
        )}
      </Link>
    </SidebarMenuItem>
  );
}

export function AppSidebar({ title, items }: { title: string; items: NavItem[] }) {
  const { t } = useTranslation();
  const { open, isMobile, isHovered } = useSidebar();
  const showContent = open || isHovered || isMobile;

  return (
    <Sidebar side="left" collapsible="icon">
      <SidebarHeader className="px-5 pt-5 pb-8">
        <span
          className={cn(
            "truncate text-title-sm font-semibold text-gray-900 dark:text-white",
            !showContent && "sr-only",
          )}
        >
          {title}
        </span>
      </SidebarHeader>
      <SidebarContent className="overflow-y-auto px-5 duration-300 ease-linear">
        <nav aria-label={t("common.nav.menu")}>
          <SidebarGroup className="p-0">
            <SidebarGroupLabel
              className={cn(
                "mb-4 flex h-auto p-0 text-xs leading-5 text-gray-500 uppercase dark:text-gray-400",
                !showContent ? "xl:justify-center" : "justify-start",
              )}
            >
              {showContent ? t("common.nav.menu") : <HorizontalDotsIcon aria-hidden="true" />}
            </SidebarGroupLabel>
            <SidebarMenu className="gap-1">
              {items.map((item) => (
                <NavLink key={item.path} item={item} showContent={showContent} />
              ))}
            </SidebarMenu>
          </SidebarGroup>
        </nav>
      </SidebarContent>
    </Sidebar>
  );
}
