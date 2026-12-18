// Shell TailAdmin untuk `/admin` dan `/platform` (FE §4, §5).
import { Outlet } from "react-router";

import { SidebarInset, SidebarProvider } from "@/shared/ui/sidebar";

import { AppHeader } from "./AppHeader";
import { AppSidebar } from "./AppSidebar";
import { ImpersonationBanner } from "./ImpersonationBanner";
import type { NavItem } from "./nav";

export function AppLayout({ title, items }: { title: string; items: NavItem[] }) {
  return (
    <SidebarProvider>
      <AppSidebar title={title} items={items} />
      <SidebarInset>
        <AppHeader />
        <ImpersonationBanner />
        <div className="mx-auto w-full max-w-(--breakpoint-2xl) p-4 md:p-6">
          <Outlet />
        </div>
      </SidebarInset>
    </SidebarProvider>
  );
}
