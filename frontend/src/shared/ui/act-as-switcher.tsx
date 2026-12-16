// `ActAsSwitcher` (FE §9, §16; PRD 3.3): pengalih *Bertindak sebagai* untuk peran yang dibatasi DSD.
// Hanya tampil bila ada peran yang tidak aktif atau server meminta pengguna memilih. Server tetap
// memeriksa DSD; penolakannya ditampilkan dengan pesan server.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { ChevronDownIcon } from "@/shared/ui/icons";
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from "@/shared/ui/popover";

export type ActAsRole = { id: string; name: string; active: boolean };

/** Pengalih tampil bila pengguna punya lebih dari satu kombinasi peran (FE §9). */
export function needsActAs(roles: readonly ActAsRole[], switchRequired: boolean): boolean {
  return roles.length > 1 && (switchRequired || roles.some((role) => !role.active));
}

export function ActAsSwitcher({
  roles,
  switchRequired,
  pending,
  error,
  onApply,
}: {
  roles: readonly ActAsRole[];
  switchRequired: boolean;
  pending: boolean;
  /** Pesan galat server dari percobaan terakhir. */
  error: string | null;
  /** `true` = berhasil; popover ditutup. */
  onApply: (roleIds: string[]) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  if (!needsActAs(roles, switchRequired)) return null;

  const activeNames = roles.filter((role) => role.active).map((role) => role.name);
  const toggle = (id: string, checked: boolean) => {
    const next = new Set(selected);
    if (checked) next.add(id);
    else next.delete(id);
    setSelected(next);
  };

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        if (next) setSelected(new Set(roles.filter((r) => r.active).map((r) => r.id)));
        setOpen(next);
      }}
    >
      <PopoverTrigger
        render={<Button variant={switchRequired ? "default" : "outline"} className="max-w-64" />}
      >
        <span className="truncate">
          {t("auth.act_as.trigger", {
            roles: activeNames.length > 0 ? activeNames.join(", ") : t("auth.act_as.none"),
          })}
        </span>
        <ChevronDownIcon className="size-4" aria-hidden="true" />
      </PopoverTrigger>
      <PopoverContent align="end" className="w-80">
        <PopoverTitle>{t("auth.act_as.title")}</PopoverTitle>
        <p className="text-muted-foreground">{t("auth.act_as.hint")}</p>
        <fieldset className="flex flex-col gap-2">
          <legend className="sr-only">{t("auth.act_as.title")}</legend>
          {roles.map((role) => (
            <label key={role.id} className="flex items-center gap-2">
              <Checkbox
                checked={selected.has(role.id)}
                onCheckedChange={(checked) => toggle(role.id, checked)}
              />
              {role.name}
            </label>
          ))}
        </fieldset>
        {error ? (
          <p role="alert" className="text-destructive">
            {error}
          </p>
        ) : null}
        <Button
          disabled={pending || selected.size === 0}
          onClick={() => void onApply([...selected]).then((ok) => ok && setOpen(false))}
        >
          {t("auth.act_as.apply")}
        </Button>
      </PopoverContent>
    </Popover>
  );
}
