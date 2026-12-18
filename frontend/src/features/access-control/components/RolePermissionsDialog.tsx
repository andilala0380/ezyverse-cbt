// Ubah izin langsung satu peran (Q-094). Izin terkunci (PRD 3.2) tidak dapat ditambahkan atau
// dilepas di sini; server menolaknya dengan `forbidden`.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { Badge } from "@/shared/ui/badge";
import { Checkbox } from "@/shared/ui/checkbox";
import { FormDialog } from "@/shared/ui/form-dialog";
import { Skeleton } from "@/shared/ui/skeleton";

import type { PermissionItem, Role } from "../api";
import { usePermissionCatalog, useSetRolePermissions } from "../queries";

/** Izin dikelompokkan menurut sumber daya (bagian sebelum `:`). */
function groupByResource(items: readonly PermissionItem[]) {
  const groups = new Map<string, PermissionItem[]>();
  for (const item of items) {
    const resource = item.key.split(":")[0] ?? item.key;
    groups.set(resource, [...(groups.get(resource) ?? []), item]);
  }
  return [...groups.entries()];
}

export function RolePermissionsDialog({ role, onClose }: { role: Role; onClose: () => void }) {
  const { t } = useTranslation();
  const catalog = usePermissionCatalog(true);
  const save = useSetRolePermissions();
  const [selected, setSelected] = useState(() => new Set(role.permissions));
  const [error, setError] = useState<string | null>(null);
  const groups = useMemo(() => groupByResource(catalog.data ?? []), [catalog.data]);
  const dirty =
    selected.size !== role.permissions.length || role.permissions.some((k) => !selected.has(k));

  const toggle = (key: string, on: boolean) =>
    setSelected((current) => {
      const next = new Set(current);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });

  return (
    <FormDialog
      open
      title={t("access.roles.edit_title", { name: role.name })}
      description={t("access.roles.edit_description")}
      submitLabel={t("access.roles.save")}
      dirty={dirty}
      pending={save.isPending}
      error={error ?? (catalog.error ? errorMessage(catalog.error) : null)}
      onSubmit={(event) => {
        event.preventDefault();
        setError(null);
        save.mutate(
          { id: role.id, keys: [...selected].sort() },
          { onSuccess: onClose, onError: (e) => setError(errorMessage(e)) },
        );
      }}
      onClose={onClose}
    >
      {catalog.isPending ? (
        <Skeleton className="h-40 w-full" />
      ) : (
        <div className="flex max-h-[60svh] flex-col gap-4 overflow-y-auto pr-1">
          {groups.map(([resource, items]) => (
            <fieldset key={resource} className="flex flex-col gap-2">
              <legend className="mb-1 text-sm font-semibold text-foreground">{resource}</legend>
              {items.map((item) => {
                const locked = item.sensitivity === "locked";
                return (
                  <label key={item.key} className="flex items-center gap-2 text-sm">
                    <Checkbox
                      checked={selected.has(item.key)}
                      disabled={locked}
                      onCheckedChange={(on) => toggle(item.key, on)}
                    />
                    <span className="font-mono">{item.key}</span>
                    {item.sensitivity !== "normal" ? (
                      <Badge variant={locked ? "destructive" : "outline"}>
                        {t(`access.sensitivity.${item.sensitivity}`)}
                      </Badge>
                    ) : null}
                  </label>
                );
              })}
            </fieldset>
          ))}
        </div>
      )}
    </FormDialog>
  );
}
