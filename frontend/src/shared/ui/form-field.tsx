// Satu field form (FE §17): label, kontrol, keterangan, dan galat. Galat berisi kode validasi
// (zod atau `details.fields` server) yang ditampilkan lewat `common.validation.<kode>`.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Label } from "@/shared/ui/label";

export function FormField({
  id,
  label,
  hint,
  error,
  children,
}: {
  id: string;
  label: string;
  hint?: string;
  /** Kode validasi, mis. `required`. */
  error?: string;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{label}</Label>
      {children}
      {hint ? (
        <p id={`${id}-hint`} className="text-xs text-muted-foreground">
          {hint}
        </p>
      ) : null}
      {error ? (
        <p id={`${id}-error`} role="alert" className="text-xs text-destructive">
          {t(`common.validation.${error}`, { defaultValue: t("common.validation.invalid") })}
        </p>
      ) : null}
    </div>
  );
}

/** Nilai `aria-describedby` kontrol untuk keterangan dan galat `FormField` yang sama. */
export function describedBy(id: string, { hint, error }: { hint?: unknown; error?: unknown }) {
  const ids = [hint ? `${id}-hint` : null, error ? `${id}-error` : null].filter(Boolean);
  return ids.length ? ids.join(" ") : undefined;
}
