// Alasan paket hanya dapat dilihat (Q-135, Q-154 opsi a), beserta tombol *Salin Paket*.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { Button } from "@/shared/ui/button";

import type { PackageAccess } from "../access";
import type { QuestionPackage } from "../api";
import { packagePath } from "../paths";
import { CopyPackageDialog } from "./PackageDialogs";

export function AccessNotice({ pkg, access }: { pkg: QuestionPackage; access: PackageAccess }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [copying, setCopying] = useState(false);
  if (access.edit) return null;
  const reason = access.shared
    ? t("question_bank.notice.shared", { name: pkg.owner_name ?? pkg.owner_username })
    : pkg.locked
      ? t("question_bank.notice.locked")
      : t("question_bank.notice.read_only");
  return (
    <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border bg-muted px-3 py-2 text-sm">
      <p role="status">
        {reason}
        {access.copy ? ` ${t("question_bank.notice.copy_hint")}` : null}
      </p>
      {access.copy ? (
        <Button variant="outline" size="sm" onClick={() => setCopying(true)}>
          {t("question_bank.package.copy")}
        </Button>
      ) : null}
      {copying ? (
        <CopyPackageDialog
          pkg={pkg}
          onClose={() => setCopying(false)}
          onCopied={(copy) => void navigate(packagePath(copy.id))}
        />
      ) : null}
    </div>
  );
}
