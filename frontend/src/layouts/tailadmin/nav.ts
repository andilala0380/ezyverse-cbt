import type { ReactNode } from "react";

import type { Permission } from "@/shared/lib/authz";

/**
 * Item menu sidebar. `labelKey` = kunci i18n; `perm` = izin untuk menampilkan, daftar = salah
 * satu cukup (FE §9).
 */
export type NavItem = {
  path: string;
  labelKey: string;
  icon: ReactNode;
  perm?: Permission;
};
