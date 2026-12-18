// Tab Peran (PRD 3.2, 3.8): peran dengan izin langsung, izin warisan, dan induknya. Izin langsung
// peran yang tidak terkunci dapat diubah (`PUT /admin/access/roles/:id/permissions`, Q-094).
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { DataTable, dataColumns } from "@/shared/ui/data-table";

import type { Role } from "../api";
import { useRoles } from "../queries";
import { RolePermissionsDialog } from "./RolePermissionsDialog";

function PermissionList({ keys, muted }: { keys: readonly string[]; muted?: boolean }) {
  const { t } = useTranslation();
  if (!keys.length) return <span className="text-muted-foreground">{t("access.roles.none")}</span>;
  return (
    <div className="flex max-w-xl flex-wrap gap-1">
      {keys.map((key) => (
        <Badge key={key} variant={muted ? "outline" : "secondary"} className="font-mono">
          {key}
        </Badge>
      ))}
    </div>
  );
}

export function RolesTab() {
  const { t } = useTranslation();
  const roles = useRoles();
  const [editing, setEditing] = useState<Role | null>(null);

  const columns = useMemo(() => {
    const col = dataColumns<Role>();
    return col.columns([
      col.accessor("name", {
        header: () => t("access.roles.name"),
        cell: ({ row }) => (
          <div className="flex flex-col gap-1">
            <span className="font-medium text-foreground">{row.original.name}</span>
            <span className="font-mono text-xs text-muted-foreground">{row.original.key}</span>
            <div className="flex gap-1">
              {row.original.is_system ? (
                <Badge variant="outline">{t("access.roles.system")}</Badge>
              ) : null}
              {row.original.is_locked ? (
                <Badge variant="outline">{t("access.roles.locked")}</Badge>
              ) : null}
            </div>
          </div>
        ),
      }),
      col.accessor("parents", {
        header: () => t("access.roles.parents"),
        cell: ({ getValue }) =>
          getValue().length
            ? getValue()
                .map((parent) => parent.name)
                .join(", ")
            : "–",
      }),
      col.accessor("permissions", {
        header: () => t("access.roles.permissions"),
        cell: ({ getValue }) => <PermissionList keys={getValue()} />,
      }),
      col.accessor("inherited_permissions", {
        header: () => t("access.roles.inherited"),
        cell: ({ getValue }) => <PermissionList keys={getValue()} muted />,
      }),
      col.display({
        id: "actions",
        header: () => <span className="sr-only">{t("access.roles.actions")}</span>,
        cell: ({ row }) =>
          row.original.is_locked ? null : (
            <Button variant="outline" size="sm" onClick={() => setEditing(row.original)}>
              {t("access.roles.edit")}
            </Button>
          ),
      }),
    ]);
  }, [t]);

  return (
    <>
      <DataTable
        caption={t("access.tabs.roles")}
        columns={columns}
        data={roles.data ?? NO_ROLES}
        getRowId={(role) => role.id}
        loading={roles.isPending}
        error={roles.error ? errorMessage(roles.error) : null}
        onRetry={() => void roles.refetch()}
        emptyText={t("access.roles.empty")}
      />
      {editing ? <RolePermissionsDialog role={editing} onClose={() => setEditing(null)} /> : null}
    </>
  );
}

const NO_ROLES: Role[] = [];
