import type { ReactNode } from "react";

/** Item menu sidebar. `labelKey` = kunci i18n; `perm` = izin untuk menampilkan (FE §9). */
export type NavItem = {
  path: string;
  labelKey: string;
  icon: ReactNode;
  perm?: string;
};
