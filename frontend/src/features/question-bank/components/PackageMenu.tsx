// Menu aksi satu paket, dipakai daftar paket dan halaman paket.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { HorizontalDotsIcon } from "@/shared/ui/icons";

import type { QuestionPackage } from "../api";
import { usePackageAccess } from "../queries";
import { CopyPackageDialog, DeletePackageDialog, RenamePackageDialog } from "./PackageDialogs";

const RENAME = "rename";
const COPY = "copy";
const DELETE = "delete";
const DIALOGS = {
  [RENAME]: RenamePackageDialog,
  [COPY]: CopyPackageDialog,
  [DELETE]: DeletePackageDialog,
};

export function PackageMenu({ pkg, onDeleted }: { pkg: QuestionPackage; onDeleted?: () => void }) {
  const { t } = useTranslation();
  const access = usePackageAccess()(pkg);
  const [open, setOpen] = useState<keyof typeof DIALOGS | null>(null);
  const Dialog = open && DIALOGS[open];
  const close = () => setOpen(null);
  if (!access.manage && !access.copy && !access.remove) return null;
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger
          render={<Button variant="ghost" size="icon-sm" />}
          aria-label={t("question_bank.actions.open", { name: pkg.name })}
        >
          <HorizontalDotsIcon aria-hidden="true" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          {access.manage ? (
            <DropdownMenuItem onClick={() => setOpen(RENAME)}>
              {t("question_bank.package.rename")}
            </DropdownMenuItem>
          ) : null}
          {access.copy ? (
            <DropdownMenuItem onClick={() => setOpen(COPY)}>
              {t("question_bank.package.copy")}
            </DropdownMenuItem>
          ) : null}
          {access.remove ? (
            <DropdownMenuItem variant="destructive" onClick={() => setOpen(DELETE)}>
              {t("question_bank.actions.delete")}
            </DropdownMenuItem>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      {Dialog ? <Dialog pkg={pkg} onClose={close} onDeleted={onDeleted} /> : null}
    </>
  );
}
