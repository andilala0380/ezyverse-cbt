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
import { ExportPackageDialog } from "./ExportPackageDialog";
import { CopyPackageDialog, DeletePackageDialog, RenamePackageDialog } from "./PackageDialogs";
import { SharePackageDialog } from "./SharePackageDialog";

const RENAME = "rename";
const COPY = "copy";
const SHARE = "share";
const DELETE = "delete";
const EXPORT = "export";
const DIALOGS = {
  [RENAME]: RenamePackageDialog,
  [COPY]: CopyPackageDialog,
  [SHARE]: SharePackageDialog,
  [DELETE]: DeletePackageDialog,
  [EXPORT]: ExportPackageDialog,
};

export function PackageMenu({
  pkg,
  timeZone,
  onDeleted,
}: {
  pkg: QuestionPackage;
  timeZone?: string;
  onDeleted?: () => void;
}) {
  const { t } = useTranslation();
  const access = usePackageAccess()(pkg);
  const [open, setOpen] = useState<keyof typeof DIALOGS | null>(null);
  const Dialog = open && DIALOGS[open];
  const close = () => setOpen(null);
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
          {access.manage ? (
            <DropdownMenuItem onClick={() => setOpen(SHARE)}>
              {t("question_bank.share.title")}
            </DropdownMenuItem>
          ) : null}
          {access.copy ? (
            <DropdownMenuItem onClick={() => setOpen(COPY)}>
              {t("question_bank.package.copy")}
            </DropdownMenuItem>
          ) : null}
          {/* Paket yang tampil boleh diekspor: isinya memang dapat dilihat (Q-156 opsi a). */}
          <DropdownMenuItem onClick={() => setOpen(EXPORT)}>
            {t("question_bank.export.title")}
          </DropdownMenuItem>
          {access.remove ? (
            <DropdownMenuItem variant="destructive" onClick={() => setOpen(DELETE)}>
              {t("question_bank.actions.delete")}
            </DropdownMenuItem>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      {Dialog ? (
        <Dialog pkg={pkg} timeZone={timeZone} onClose={close} onDeleted={onDeleted} />
      ) : null}
    </>
  );
}
