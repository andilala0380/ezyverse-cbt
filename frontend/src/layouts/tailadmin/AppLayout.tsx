// Shell TailAdmin untuk `/admin` dan `/platform` (FE §4, §5).
import type { ReactNode } from "react";
import { Outlet } from "react-router";

import { SidebarInset, SidebarProvider } from "@/shared/ui/sidebar";

import { AppHeader } from "./AppHeader";
import { AppSidebar } from "./AppSidebar";
import { ImpersonationBanner } from "./ImpersonationBanner";
import type { NavItem } from "./nav";

export function AppLayout({
  title,
  items,
  actions,
}: {
  title: string;
  items: NavItem[];
  /** Tombol tambahan di header, mis. lonceng staf sekolah. */
  actions?: ReactNode;
}) {
  return (
    <SidebarProvider>
      <AppSidebar title={title} items={items} />
      <SidebarInset>
        <AppHeader actions={actions} />
        <ImpersonationBanner />
        <div className="mx-auto w-full max-w-(--breakpoint-2xl) p-4 md:p-6">
          <Outlet />
        </div>
      </SidebarInset>
    </SidebarProvider>
  );
}
