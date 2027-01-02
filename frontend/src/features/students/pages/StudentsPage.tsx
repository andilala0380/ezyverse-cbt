// Halaman Siswa (PRD MST-01..03, MST-05, MST-10; Q-144 opsi a): pencarian, saringan, dan cursor dari
// server; tambah, ubah, aktifkan/nonaktifkan, hapus, aksi massal, serta import Excel dan ZIP foto.
// Akses halaman `master:view`; tombol ubah untuk `master:manage`, *Buka Kunci* untuk
// `accounts:unlock` (AUTH-02), dan *Buat Password Baru* untuk `credentials:reset` (AUTH-10).
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { SkipItem } from "@/shared/lib/bulk";
import { useCursorPager } from "@/shared/lib/cursor";
import { useImportJob } from "@/shared/lib/import-job";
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
import { BulkSelectControls, useRowSelection } from "@/shared/ui/bulk-select";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { ImportDialog, type ImportSpec } from "@/shared/ui/import-dialog";
import { Input } from "@/shared/ui/input";
import { SearchableSelect } from "@/shared/ui/searchable-select";

import { deleteStudent, importPhotos, importStudents, updateStudent, type Student } from "../api";
import { ResetPasswordDialog } from "../components/ResetPasswordDialog";
import { StudentFormDialog } from "../components/StudentFormDialog";
import { studentKeys, useStudentOptions, useStudents } from "../queries";

const NO_ROWS: Student[] = [];
const MIB = 1024 * 1024;

type Dialog =
  | { kind: "create" }
  | { kind: "edit"; student: Student }
  | { kind: "single"; action: AccountAction; student: Student }
  | { kind: "bulk"; action: AccountAction }
  | { kind: "unlock"; students: readonly Student[] }
  | { kind: "reset"; students: readonly Student[] }
  | { kind: "import" }
  | { kind: "photos" };

const dialogs = {
  create: (): Dialog => ({ kind: "create" }),
  edit: (student: Student): Dialog => ({ kind: "edit", student }),
  single: (action: AccountAction, student: Student): Dialog => ({
    kind: "single",
    action,
    student,
  }),
  bulk: (action: AccountAction): Dialog => ({ kind: "bulk", action }),
  unlock: (students: readonly Student[]): Dialog => ({ kind: "unlock", students }),
  reset: (students: readonly Student[]): Dialog => ({ kind: "reset", students }),
  import: (): Dialog => ({ kind: "import" }),
  photos: (): Dialog => ({ kind: "photos" }),
};

const FILTERS = ["class_id", "session_slot_id", "room_id"] as const;
type Filters = Record<(typeof FILTERS)[number], string | null>;
const NO_FILTERS: Filters = { class_id: null, session_slot_id: null, room_id: null };

const COLUMNS = ["username", "nama", "kelas", "nisn", "agama", "sesi", "ruang", "password"];
const REQUIRED_COLUMNS = ["username", "nama", "kelas"];

const labelOf = (student: Student) => `${student.name} (${student.username})`;

export default function StudentsPage() {
  const { t } = useTranslation();
  const client = useQueryClient();
  const canManage = useCan("master:manage");
  const canUnlock = useCan("accounts:unlock");
  const canReset = useCan("credentials:reset");
  const canAct = canManage || canUnlock || canReset;
  const pager = useCursorPager();
  const options = useStudentOptions();
  const [search, setSearch] = useState("");
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const [locked, setLocked] = useState(false);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const close = () => setDialog(null);
  const q = useDebounced(search.trim());
  const excel = useImportJob(importStudents, studentKeys.lists);
  const photos = useImportJob(importPhotos, studentKeys.lists);

  const list = useStudents({
    q: q || undefined,
    class_id: filters.class_id ?? undefined,
    session_slot_id: filters.session_slot_id ?? undefined,
    room_id: filters.room_id ?? undefined,
    login_locked: locked ? "true" : undefined,
    pageSize: pager.pageSize,
    cursor: pager.cursor,
  });
  const rows = list.data?.items ?? NO_ROWS;
  const selection = useRowSelection(rows);
  const filtered = Boolean(q) || locked || FILTERS.some((name) => filters[name]);

  // Halaman yang menjadi kosong (misalnya setelah hapus massal) kembali ke awal.
  const emptyPage = list.isSuccess && rows.length === 0 && pager.canPrev;
  const { reset } = pager;
  useEffect(() => {
    if (emptyPage) reset();
  }, [emptyPage, reset]);

  const act = async (action: AccountAction, student: Student) => {
    if (action === "delete") return deleteStudent(student.id);
    if (student.status === "blocked_violation") {
      throw new SkipItem("account_blocked_violation", t("common.accounts.blocked"));
    }
    const active = action === "activate";
    const saved = await updateStudent(student.id, { is_active: active });
    if (active && saved.status !== "active") {
      throw new SkipItem("account_blocked_violation", t("common.accounts.blocked"));
    }
  };
  const refresh = () => client.invalidateQueries({ queryKey: studentKeys.lists });

  const columns = useMemo(() => {
    const col = dataColumns<Student>();
    const none = <span className="text-muted-foreground">–</span>;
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
        header: () => t("students.fields.name"),
        cell: ({ row }) => (
          <div className="flex items-center gap-3">
            {row.original.photo_url ? (
              <img
                src={row.original.photo_url}
                alt=""
                loading="lazy"
                className="size-8 shrink-0 rounded-full object-cover"
              />
            ) : null}
            <span className="font-medium text-foreground">{row.original.name}</span>
          </div>
        ),
      }),
      col.accessor("username", { header: () => t("students.fields.username") }),
      col.accessor("nisn", {
        header: () => t("students.fields.nisn"),
        cell: ({ getValue }) => getValue() ?? none,
      }),
      col.accessor("class_code", { header: () => t("students.fields.class_id") }),
      col.accessor("session_slot_name", {
        header: () => t("students.fields.session_slot_id"),
        cell: ({ getValue }) => getValue() ?? none,
      }),
      col.accessor("room_name", {
        header: () => t("students.fields.room_id"),
        cell: ({ getValue }) => getValue() ?? none,
      }),
      col.accessor("status", {
        header: () => t("students.fields.status"),
        cell: ({ row }) => (
          <AccountStatusBadge status={row.original.status} locked={row.original.login_locked} />
        ),
      }),
      ...(canAct
        ? [
            col.display({
              id: "actions",
              header: () => <span className="sr-only">{t("common.accounts.column")}</span>,
              cell: ({ row: { original: student } }) => (
                <AccountRowActions
                  name={labelOf(student)}
                  status={student.status}
                  manage={
                    canManage
                      ? {
                          onEdit: () => setDialog(dialogs.edit(student)),
                          onAction: (action) => setDialog(dialogs.single(action, student)),
                        }
                      : null
                  }
                  extra={[
                    ...(canUnlock && student.login_locked
                      ? [
                          {
                            label: t("common.accounts.unlock.action"),
                            onSelect: () => setDialog(dialogs.unlock([student])),
                          },
                        ]
                      : []),
                    ...(canReset
                      ? [
                          {
                            label: t("students.reset_password.action"),
                            onSelect: () => setDialog(dialogs.reset([student])),
                          },
                        ]
                      : []),
                  ]}
                />
              ),
            }),
          ]
        : []),
    ]);
  }, [t, canManage, canUnlock, canReset, canAct, selection]);

  const filterOptions = {
    class_id: (options.classes.data ?? []).map((item) => ({
      value: item.id,
      label: item.class_code,
    })),
    session_slot_id: (options.sessionSlots.data ?? []).map((item) => ({
      value: item.id,
      label: item.name,
    })),
    room_id: (options.rooms.data ?? []).map((item) => ({ value: item.id, label: item.name })),
  };

  const excelSpec: ImportSpec = {
    title: t("students.import.title"),
    description: t("students.import.description"),
    accept: ".xlsx",
    maxBytes: 5 * MIB,
    columns: COLUMNS.map((name) => ({
      name,
      required: REQUIRED_COLUMNS.includes(name),
      hint: t(`students.import.columns.${name}`),
    })),
    fieldHeader: t("students.import.field"),
  };
  const photoSpec: ImportSpec = {
    title: t("students.photos.title"),
    description: t("students.photos.description"),
    accept: ".zip",
    maxBytes: 100 * MIB,
    columns: [],
    fieldHeader: t("students.photos.field"),
  };

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-title-lg font-semibold text-foreground">{t("students.title")}</h1>
        {canManage ? (
          <div className="flex flex-wrap gap-2">
            <Button variant="outline" onClick={() => setDialog(dialogs.photos())}>
              {t("students.photos.open")}
            </Button>
            <Button variant="outline" onClick={() => setDialog(dialogs.import())}>
              {t("students.import.open")}
            </Button>
            <Button onClick={() => setDialog(dialogs.create())}>{t("students.create")}</Button>
          </div>
        ) : null}
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Input
          type="search"
          className="w-full sm:w-64"
          maxLength={100}
          aria-label={t("students.search")}
          placeholder={t("students.search")}
          value={search}
          onChange={(event) => {
            setSearch(event.target.value);
            pager.reset();
          }}
        />
        {FILTERS.map((name) => (
          <SearchableSelect
            key={name}
            options={filterOptions[name]}
            value={filters[name]}
            onChange={(value) => {
              setFilters((current) => ({ ...current, [name]: value }));
              pager.reset();
            }}
            label={t("students.filter", { field: t(`students.fields.${name}`) })}
            placeholder={t(`students.all.${name}`)}
            emptyText={t("students.form.no_options")}
            clearable
            className="w-full sm:w-44"
          />
        ))}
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
          {canReset ? (
            <Button
              variant="outline"
              disabled={selection.items.length === 0}
              onClick={() => setDialog(dialogs.reset(selection.items))}
            >
              {t("students.reset_password.action")}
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
        caption={t("students.title")}
        columns={columns}
        data={rows}
        getRowId={(row) => row.id}
        loading={list.isPending}
        error={list.error ? errorMessage(list.error) : null}
        onRetry={() => void list.refetch()}
        emptyText={filtered ? t("students.empty_search") : t("students.empty")}
        pagination={{ pager, nextCursor: list.data?.next_cursor }}
      />

      {dialog?.kind === "create" || dialog?.kind === "edit" ? (
        <StudentFormDialog
          student={dialog.kind === "edit" ? dialog.student : null}
          options={options}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "single" ? (
        <AccountConfirmDialog
          action={dialog.action}
          name={labelOf(dialog.student)}
          run={async () => {
            await act(dialog.action, dialog.student);
            if (dialog.action === "delete") selection.setMany([dialog.student.id], false);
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
            const student = selection.items.find((row) => row.id === id);
            if (student) await act(dialog.action, student);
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
          items={dialog.students.map((row) => ({ id: row.user_id, label: labelOf(row) }))}
          onChanged={(users) => {
            const opened = dialog.students.filter((row) => users.includes(row.user_id));
            selection.setMany(
              opened.map((row) => row.id),
              false,
            );
            void refresh();
          }}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "reset" ? (
        <ResetPasswordDialog
          items={dialog.students.map((row) => ({ id: row.id, label: labelOf(row) }))}
          onChanged={(processed) => {
            selection.setMany(processed, false);
            void refresh();
          }}
          onClose={close}
        />
      ) : null}
      {dialog?.kind === "import" ? (
        <ImportDialog spec={excelSpec} importer={excel} onClose={close} />
      ) : null}
      {dialog?.kind === "photos" ? (
        <ImportDialog spec={photoSpec} importer={photos} onClose={close} />
      ) : null}
    </section>
  );
}
