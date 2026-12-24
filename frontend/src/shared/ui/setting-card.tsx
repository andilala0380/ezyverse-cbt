// `SettingCard` (FE §16, PRD EXM-02): ikon dan kontrol di atas, judul satu baris, tinggi seragam.
// Keterangan tampil sebagai tooltip pada tombol info dan dihubungkan ke kontrol lewat
// `aria-describedby`, sehingga pembaca layar tetap mendengarnya tanpa membuka tooltip.
import { useId, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";
import { InfoCircleIcon } from "@/shared/ui/icons";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/shared/ui/tooltip";

export type SettingControlProps = { "aria-labelledby": string; "aria-describedby": string };

export function SettingCard({
  icon,
  title,
  description,
  error,
  children,
  className,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  /** Pesan galat yang sudah diterjemahkan. */
  error?: string;
  /** Kontrol kartu (sakelar atau isian) dengan atribut aksesibilitas yang sudah disiapkan. */
  children: (control: SettingControlProps) => ReactNode;
  className?: string;
}) {
  const { t } = useTranslation();
  const id = useId();
  const titleId = `${id}-title`;
  const descriptionId = `${id}-description`;
  const errorId = `${id}-error`;
  return (
    <div
      className={cn(
        "flex h-full min-h-28 flex-col justify-between gap-3 rounded-xl border border-border bg-card p-4 data-invalid:border-destructive",
        className,
      )}
      data-invalid={error ? "" : undefined}
    >
      <div className="flex items-start justify-between gap-2">
        <span className="text-muted-foreground [&_svg]:size-5" aria-hidden="true">
          {icon}
        </span>
        {children({
          "aria-labelledby": titleId,
          "aria-describedby": error ? `${descriptionId} ${errorId}` : descriptionId,
        })}
      </div>
      <div className="flex items-center gap-1">
        <span id={titleId} className="truncate text-sm font-medium text-foreground">
          {title}
        </span>
        <Tooltip>
          <TooltipTrigger
            className="shrink-0 rounded-full text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
            aria-label={t("common.setting.info", { title })}
          >
            <InfoCircleIcon className="size-4" aria-hidden="true" />
          </TooltipTrigger>
          <TooltipContent>{description}</TooltipContent>
        </Tooltip>
        <span id={descriptionId} className="sr-only">
          {description}
        </span>
      </div>
      {error ? (
        <p id={errorId} role="alert" className="-mt-2 text-xs text-destructive">
          {error}
        </p>
      ) : null}
    </div>
  );
}
