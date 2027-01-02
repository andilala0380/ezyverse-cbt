// Halaman Guru & Staf (PRD MST-08, MST-10, SET-05; Q-109, Q-142, Q-144 opsi a): pencarian, saringan,
// dan cursor dari server; tambah, ubah nama, ganti password, aktifkan/nonaktifkan, hapus, aksi
// massal, dan import Excel. Akses halaman `users:view`; tombol ubah untuk `users:manage`, *Buka
// Kunci* untuk `accounts:unlock` (AUTH-02).
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { SkipItem } from "@/shared/lib/bulk";
import { useCursorPager } from "@/shared/lib/cursor";
import { useImportJob } from "@/shared/lib/import-job";
import { useLoadedMe } from "@/shared/lib/me";
import { useDebounced } from "@/shared/lib/use-debounced";
import {
  AccountBulkButtons,
  AccountBulkDialog,
  AccountConfirmDialog,
  AccountRowActions,
  AccountStatusBadge,
  LockedFilter,
  type AccountAction,
} from "@/shared/ui/account-actions";
import { AccountUnlockDialog } from "@/shared/ui/account-batch-dialog";
import { Badge } from "@/shared/ui/badge";
import { BulkSelectControls, useRowSelection } from "@/shared/ui/bulk-select";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { ImportDialog, type ImportSpec } from "@/shared/ui/import-dialog";
import { Input } from "@/shared/ui/input";
import { OptionSelect } from "@/shared/ui/option-select";

import { deleteStaff, importStaff, updateStaff, type SavedStaff, type Staff } from "../api";
import {
  GeneratedPasswordDialog,
  StaffCreateDialog,
  StaffNameDialog,
  StaffPasswordDialog,
} from "../components/StaffDialogs";
import { staffKeys, useStaff } from "../queries";
import { STAFF_ROLES } from "../schema";

const NO_ROWS: Staff[] = [];
const MAX_XLSX = 5 * 1024 * 1024;
const ALL = "all";
const COLUMNS = ["username", "nama", "peran", "password"];
const REQUIRED_COLUMNS = ["username", "nama"];

type Dialog =
  | { kind: "create" }
  | { kind: "edit"; staff: Staff }
  | { kind: "password"; staff: Staff }
  | { kind: "generated"; username: string; password: string }
  | { kind: "single"; action: AccountAction; staff: Staff }
  | { kind: "bulk"; action: AccountAction }
  | { kind: "unlock"; staff: readonly Staff[] }
  | { kind: "import" };

const dialogs = {
  create: (): Dialog => ({ kind: "create" }),
  edit: (staff: Staff): Dialog => ({ kind: "edit", staff }),
  password: (staff: Staff): Dialog => ({ kind: "password", staff }),
  single: (action: AccountAction, staff: Staff): Dialog => ({ kind: "single", action, staff }),
  bulk: (action: AccountAction): Dialog => ({ kind: "bulk", action }),
  unlock: (staff: readonly Staff[]): Dialog => ({ kind: "unlock", staff }),
  import: (): Dialog => ({ kind: "import" }),
};

/** Akun tanpa nama (misalnya admin pertama) ditampilkan dengan username-nya. */
const labelOf = (staff: Staff) =>
  staff.name ? `${staff.name} (${staff.username})` : staff.username;

export default function StaffPage() {
  const { t } = useTranslation();
  const client = useQueryClient();
  const canManage = useCan("users:manage");
  const canUnlock = useCan("accounts:unlock");
  const canAct = canManage || canUnlock;
  const selfId = useLoadedMe()?.user.id;
  const pager = useCursorPager();
  const [search, setSearch] = useState("");
  const [role, setRole] = useState(ALL);
  const [active, setActive] = useState(ALL);
  const [locked, setLocked] = useState(false);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const close = () => setDialog(null);
  const q = useDebounced(search.trim());
  const excel = useImportJob(importStaff, staffKeys.all);

  const list = useStaff({
    q: q || undefined,
    role: role === ALL ? undefined : role,
    is_active: active === ALL ? undefined : active,
    login_locked: locked ? "true" : undefined,
    pageSize: pager.pageSize,
    cursor: pager.cursor,
  });
  const rows = list.data?.items ?? NO_ROWS;
  const selection = useRowSelection(rows);
  const filtered = Boolean(q) || role !== ALL || active !== ALL || locked;

  // Halaman yang menjadi kosong (misalnya setelah hapus massal) kembali ke awal.
  const emptyPage = list.isSuccess && rows.length === 0 && pager.canPrev;
  const { reset } = pager;
  useEffect(() => {
    if (emptyPage) reset();
  }, [emptyPage, reset]);

  /** Alasan batasan (SET-05) dengan pesan yang jelas; galat lain diteruskan. */
  const explain = useCallback(
    (error: unknown): unknown => {
      if (!(error instanceof ApiError) || error.code !== "constraint_violation") return error;
      const key = `staff.constraints.${String(error.details.constraint)}`;
      return new SkipItem(error.code, t(key, { defaultValue: errorMessage(error) }));
    },
    [t],
  );

  const act = async (action: AccountAction, staff: Staff) => {
    if (action !== "delete" && staff.status === "blocked_violation") {
      throw new SkipItem("account_blocked_violation", t("common.accounts.blocked"));
    }
    try {
      if (action === "delete") await deleteStaff(staff.id);
      else await updateStaff(staff.id, { is_active: action === "activate" });
    } catch (error) {
      throw explain(error);
    }
  };
  const refresh = () => client.invalidateQueries({ queryKey: staffKeys.all });

  const onSaved = (saved: SavedStaff) =>
    setDialog(
      saved.generated_password
        ? { kind: "generated", username: saved.username, password: saved.generated_password }
        : null,
    );

  const columns = useMemo(() => {
    const col = dataColumns<Staff>();
    return col.columns([
      ...(selection.active
        ? [
            col.display({
              id: "select",
              header: () => <span className="sr-only">{t("common.bulk.column")}</span>,
              cell: ({ row }) => (
                <Checkbox
                  aria-label={t("common.bulk.select_row", { name: labelOf(row.original) })}
                  checked={selection.selected.has(row.original.id)}
                  onCheckedChange={(checked) => selection.toggle(row.original.id, checked)}
                />
              ),
            }),
          ]
        : []),
      col.accessor("name", {
        header: () => t("staff.fields.name"),
        cell: ({ row }) => (
          <div className="flex flex-wrap items-center gap-2">
            {row.original.name ? (
              <span className="font-medium text-foreground">{row.original.name}</span>
            ) : (
              <span className="text-muted-foreground italic">{t("staff.no_name")}</span>
            )}
            {row.original.is_primary ? <Badge variant="outline">{t("staff.primary")}</Badge> : null}
            {row.original.id === selfId ? <Badge variant="outline">{t("staff.self")}</Badge> : null}
          </div>
        ),
      }),
      col.accessor("username", { header: () => t("staff.fields.username") }),
      col.accessor("role", {
        header: () => t("staff.fields.role"),
        cell: ({ getValue }) => t(`staff.roles.${getValue()}`, { defaultValue: getValue() }),
      }),
      col.accessor("status", {
        header: () => t("staff.fields.status"),
        cell: ({ row }) => (
          <AccountStatusBadge status={row.original.status} locked={row.original.login_locked} />
        ),
      }),
      ...(canAct
        ? [
            col.display({
              id: "actions",
              header: () => <span className="sr-only">{t("common.accounts.column")}</span>,
              cell: ({ row }) => {
                const staff = row.original;
                return (
                  <AccountRowActions
                    name={labelOf(staff)}
                    status={staff.status}
                    isProtected={staff.is_primary || staff.id === selfId}
                    manage={
                      canManage
                        ? {
                            onEdit: () => setDialog(dialogs.edit(staff)),
                            onAction: (action) => setDialog(dialogs.single(action, staff)),
                          }
                        : null
                    }
                    extra={[
                      ...(canManage
                        ? [
                            {
                              label: t("staff.password.action"),
                              onSelect: () => setDialog(dialogs.password(staff)),
                            },
                          ]
                        : []),
                      ...(canUnlock && staff.login_locked
                        ? [
                            {
                              label: t("common.accounts.unlock.action"),
                              onSelect: () => setDialog(dialogs.unlock([staff])),
                            },
                          ]
                        : []),
                    ]}
                  />
                );
              },
            }),
          ]
        : []),
    ]);
  }, [t, canManage, canUnlock, canAct, selection, selfId]);

  const roleOptions = [
    { value: ALL, label: t("staff.filter.all_roles") },
    ...STAFF_ROLES.map(({ key }) => ({ value: key, label: t(`staff.roles.${key}`) })),
  ];
  const statusOptions = [
    { value: ALL, label: t("staff.filter.all_statuses") },
    { value: "true", label: t("common.accounts.status.active") },
    { value: "false", label: t("staff.filter.not_active") },
  ];
  const spec: ImportSpec = {
    title: t("staff.import.title"),
    description: t("staff.import.description"),
    accept: ".xlsx",
    maxBytes: MAX_XLSX,
    columns: COLUMNS.map((name) => ({
      name,
      required: REQUIRED_COLUMNS.includes(name),
      hint: t(`staff.import.columns.${name}`),
    })),
    fieldHeader: t("staff.import.field"),
  };

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-title-lg font-semibold text-foreground">{t("staff.title")}</h1>
        {canManage ? (
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" onClick={() => setDialog(dialogs.import())}>
              {t("staff.import.open")}
            </Button>
            <Button onClick={() => setDialog(dialogs.create())}>{t("staff.create")}</Button>
          </div>
        ) : null}
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Input
          type="search"
          className="w-full sm:w-64"
          maxLength={100}
          aria-label={t("staff.search")}
          placeholder={t("staff.search")}
          value={search}
          onChange={(event) => {
            setSearch(event.target.value);
            pager.reset();
          }}
        />
        <OptionSelect
          label={t("staff.filter.role")}
          options={roleOptions}
          value={role}
          onChange={(value) => {
            setRole(value);
            pager.reset();
          }}
          className="w-full sm:w-52"
        />
        <OptionSelect
          label={t("staff.filter.status")}
          options={statusOptions}
          value={active}
          onChange={(value) => {
            setActive(value);
            pager.reset();
          }}
          className="w-full sm:w-44"
        />
        <LockedFilter
          checked={locked}
          onChange={(on) => {
            setLocked(on);
            pager.reset();
          }}
        />
      </div>
      {canAct ? (
        <BulkSelectControls selection={selection} visibleIds={rows.map((row) => row.id)}>
          {canUnlock ? (
            <Button
              variant="outline"
              disabled={selection.items.length === 0}
              onClick={() => setDialog(dialogs.unlock(selection.items))}
            >
              {t("common.accounts.unlock.action")}
            </Button>
          ) : null}
          {canManage ? (
            <AccountBulkButtons
              disabled={selection.items.length === 0}
              onAction={(action) => setDialog(dialogs.bulk(action))}
            />
          ) : null}
        </BulkSelectControls>
      ) : null}
      <DataTable
        caption={t("staff.title")}
        columns={columns}
        data={rows}
        getRowId={(row) => row.id}
        loading={list.isPending}
        error={list.error ? errorMessage(list.error) : null}
        onRetry={() => void list.refetch()}
        emptyText={filtered ? t("staff.empty_search") : t("staff.empty")}
        pagination={{ pager, nextCursor: list.data?.next_cursor }}
      />

      {dialog?.kind === "create" ? <StaffCreateDialog onSaved={onSaved} onClose={close} /> : null}
      {dialog?.kind === "edit" ? (
        <StaffNameDialog staff={dialog.staff} onSaved={onSaved} onClose={close} />
      ) : null}
      {dialog?.kind === "password" ? (
        <StaffPasswordDialog
          staff={dialog.staff}
          isSelf={dialog.staff.id === selfId}
          onSaved={onSaved}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "generated" ? (
        <GeneratedPasswordDialog
          username={dialog.username}
          password={dialog.password}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "single" ? (
        <AccountConfirmDialog
          action={dialog.action}
          name={labelOf(dialog.staff)}
          run={async () => {
            await act(dialog.action, dialog.staff);
            if (dialog.action === "delete") selection.setMany([dialog.staff.id], false);
            await refresh();
          }}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "bulk" ? (
        <AccountBulkDialog
          action={dialog.action}
          items={selection.items.map((row) => ({ id: row.id, label: labelOf(row) }))}
          run={async (id) => {
            const staff = selection.items.find((row) => row.id === id);
            if (staff) await act(dialog.action, staff);
          }}
          onDone={(result) => {
            selection.setMany(result.processed, false);
            void refresh();
          }}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "unlock" ? (
        <AccountUnlockDialog
          items={dialog.staff.map((row) => ({ id: row.id, label: labelOf(row) }))}
          onChanged={(processed) => {
            selection.setMany(processed, false);
            void refresh();
          }}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "import" ? (
        <ImportDialog spec={spec} importer={excel} onClose={close} />
      ) : null}
    </section>
  );
}
