// Tab Penugasan (Q-096): daftar dengan filter pengguna dan peran, penugasan baru, dan hapus.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCursorPager } from "@/shared/lib/cursor";
import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { Label } from "@/shared/ui/label";
import { OptionSelect } from "@/shared/ui/option-select";

import type { Assignment, Role } from "../api";
import { useAssignments, useDeleteAssignment, useRoles } from "../queries";
import { AssignDialog } from "./AssignDialog";
import { UserPicker, ValidityLabel } from "./pickers";
import { ScopeLabel } from "./scope";

const ANY = "any";

export function AssignmentsTab() {
  const { t } = useTranslation();
  const [userId, setUserId] = useState<string | null>(null);
  const [roleId, setRoleId] = useState<string>(ANY);
  const pager = useCursorPager();
  const roles = useRoles();
  const assignments = useAssignments({
    userId,
    roleId: roleId === ANY ? null : roleId,
    pageSize: pager.pageSize,
    cursor: pager.cursor,
  });
  const [creating, setCreating] = useState(false);
  const [removing, setRemoving] = useState<Assignment | null>(null);
  const remove = useDeleteAssignment();
  const [removeError, setRemoveError] = useState<string | null>(null);

  const columns = useMemo(() => {
    const col = dataColumns<Assignment>();
    return col.columns([
      col.accessor((row) => row.user.username, {
        id: "user",
        header: () => t("access.fields.user"),
      }),
      col.accessor((row) => row.role.name, { id: "role", header: () => t("access.fields.role") }),
      col.accessor("scope", {
        header: () => t("access.fields.scope"),
        cell: ({ getValue }) => <ScopeLabel scope={getValue()} />,
      }),
      col.accessor("valid_from", {
        header: () => t("access.fields.validity"),
        cell: ({ row }) => (
          <ValidityLabel from={row.original.valid_from} until={row.original.valid_until} />
        ),
      }),
      col.accessor((row) => row.granted_by?.username ?? null, {
        id: "granted_by",
        header: () => t("access.fields.granted_by"),
        cell: ({ getValue }) => getValue() ?? t("access.assignments.system"),
      }),
      col.display({
        id: "actions",
        header: () => <span className="sr-only">{t("access.assignments.actions")}</span>,
        cell: ({ row }) => (
          <Button
            variant="outline"
            size="sm"
            onClick={() => {
              setRemoveError(null);
              setRemoving(row.original);
            }}
            aria-label={t("access.assignments.remove_label", {
              user: row.original.user.username,
              role: row.original.role.name,
            })}
          >
            {t("access.assignments.remove")}
          </Button>
        ),
      }),
    ]);
  }, [t]);

  const roleOptions = [
    { value: ANY, label: t("access.assignments.any_role") },
    ...(roles.data ?? []).map((role) => ({ value: role.id, label: role.name })),
  ];

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-end gap-3">
        <div className="flex min-w-64 flex-col gap-1.5">
          <Label htmlFor="assignments-user">{t("access.fields.user")}</Label>
          <UserPicker
            id="assignments-user"
            value={userId}
            onChange={(value) => {
              setUserId(value);
              pager.reset();
            }}
          />
        </div>
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="assignments-role">{t("access.fields.role")}</Label>
          <OptionSelect
            id="assignments-role"
            options={roleOptions}
            value={roleId}
            onChange={(value) => {
              setRoleId(value);
              pager.reset();
            }}
          />
        </div>
        <Button className="ml-auto" onClick={() => setCreating(true)}>
          {t("access.assign.open")}
        </Button>
      </div>
      <DataTable
        caption={t("access.tabs.assignments")}
        columns={columns}
        data={assignments.data?.items ?? NO_ASSIGNMENTS}
        getRowId={(row) => row.id}
        loading={assignments.isPending}
        error={assignments.error ? errorMessage(assignments.error) : null}
        onRetry={() => void assignments.refetch()}
        emptyText={t("access.assignments.empty")}
        pagination={{ pager, nextCursor: assignments.data?.next_cursor }}
      />
      {creating ? (
        <AssignDialog roles={roles.data ?? NO_ROLES} onClose={() => setCreating(false)} />
      ) : null}
      <ConfirmDialog
        open={removing !== null}
        title={t("access.assignments.remove_title")}
        description={
          removing
            ? t("access.assignments.remove_description", {
                user: removing.user.username,
                role: removing.role.name,
              })
            : ""
        }
        confirmLabel={t("access.assignments.remove")}
        destructive
        pending={remove.isPending}
        error={removeError}
        onConfirm={() => {
          if (!removing) return;
          remove.mutate(removing.id, {
            onSuccess: () => setRemoving(null),
            onError: (e) => setRemoveError(errorMessage(e)),
          });
        }}
        onCancel={() => setRemoving(null)}
      />
    </div>
  );
}

const NO_ASSIGNMENTS: Assignment[] = [];
const NO_ROLES: Role[] = [];
