// Header TailAdmin (diadaptasi dari `components/layout/app-layout/header` TailAdmin React 2.5.1,
// MIT, lihat LICENSE.md): tanpa kotak pencarian, notifikasi demo, dan pilihan bahasa demo.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { api, errorMessage } from "@/shared/lib/api-client";
import { cn } from "@/shared/lib/cn";
import { useLoadedMe, useSetSessionRoles } from "@/shared/lib/me";
import { useSession } from "@/shared/lib/session";
import { useTheme } from "@/shared/lib/theme";
import { ActAsSwitcher } from "@/shared/ui/act-as-switcher";
import { Button } from "@/shared/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import {
  ChevronDownIcon,
  LogOutIcon,
  MenuTwoIcon,
  MoonIcon,
  SunIcon,
  UserCircleIcon,
  XIcon,
} from "@/shared/ui/icons";
import { useSidebar } from "@/shared/ui/sidebar";

function ThemeToggleButton() {
  const { t } = useTranslation();
  const { mode, toggle } = useTheme();
  return (
    <Button
      variant="outline"
      size="icon-lg"
      aria-label={t(mode === "dark" ? "common.header.theme_light" : "common.header.theme_dark")}
      onClick={toggle}
    >
      {mode === "dark" ? <SunIcon aria-hidden="true" /> : <MoonIcon aria-hidden="true" />}
    </Button>
  );
}

/** *Bertindak sebagai* (FE §9) dari `me` yang dimuat `SessionScope`; kosong di host platform. */
function RoleSwitcher() {
  const me = useLoadedMe();
  const setRoles = useSetSessionRoles();
  if (!me) return null;
  return (
    <ActAsSwitcher
      roles={me.roles}
      switchRequired={me.role_switch_required}
      pending={setRoles.isPending}
      error={setRoles.error ? errorMessage(setRoles.error) : null}
      onApply={(roleIds) =>
        setRoles.mutateAsync(roleIds).then(
          () => true,
          () => false,
        )
      }
    />
  );
}

function UserMenu() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const user = useSession((s) => s.user);
  const clear = useSession((s) => s.clear);
  const impersonating = useSession((s) => s.impersonating);

  const logout = async () => {
    // Sesi lokal tetap dikosongkan walaupun server gagal dihubungi.
    await api.POST("/api/v1/auth/logout").catch(() => undefined);
    clear();
    // Impersonasi: `/auth/logout` tanpa efek (Q-105); token dibuang dan tab ditutup bila bisa.
    if (impersonating) window.close();
    void navigate(impersonating ? "/impersonate" : "/login", { replace: true });
  };

  return (
    <DropdownMenu>
      {/* Nama aksesibel memuat teks yang terlihat (WCAG 2.5.3), lalu tujuan tombol. */}
      <DropdownMenuTrigger className="flex items-center gap-2 text-gray-700 dark:text-gray-400">
        <UserCircleIcon className="size-6" aria-hidden="true" />
        <span className="text-sm font-medium">{user?.username}</span>
        <span className="sr-only">{t("common.user_menu.open")}</span>
        <ChevronDownIcon className="size-5 text-gray-500 dark:text-gray-400" aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" sideOffset={12} className="w-60">
        <DropdownMenuLabel className="text-xs text-muted-foreground">
          {t("common.user_menu.version", { version: __APP_VERSION__ })}
        </DropdownMenuLabel>
        <DropdownMenuSeparator />
        <DropdownMenuItem onClick={() => void logout()}>
          <LogOutIcon className="size-5" aria-hidden="true" />
          {impersonating ? t("common.user_menu.end_impersonation") : t("common.user_menu.logout")}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export function AppHeader({ actions }: { actions?: ReactNode }) {
  const { t } = useTranslation();
  const { openMobile, toggleSidebar } = useSidebar();
  return (
    <header className="sticky top-0 z-50 flex w-full shrink-0 border-b border-gray-200 bg-white dark:border-gray-800 dark:bg-gray-900">
      <div className="flex grow items-center justify-between gap-4 px-3 py-3 xl:px-6 xl:py-4">
        <Button
          variant="outline"
          size="icon"
          className={cn("text-gray-500 lg:size-11 dark:text-gray-400")}
          onClick={toggleSidebar}
          aria-label={t("common.sidebar.toggle")}
        >
          {openMobile ? (
            <XIcon className="size-6" aria-hidden="true" />
          ) : (
            <MenuTwoIcon className="size-auto! rtl:-scale-x-100" aria-hidden="true" />
          )}
        </Button>
        <div className="flex items-center gap-3">
          <RoleSwitcher />
          {actions}
          <ThemeToggleButton />
          <UserMenu />
        </div>
      </div>
    </header>
  );
}
