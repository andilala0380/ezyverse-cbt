// Satu tab data master (PRD MST-10; Q-138 opsi a): pencarian dan jumlah baris 10/25/50/100/Semua
// di browser atas daftar utuh, Pilih Banyak dengan *Hapus terpilih*, serta tambah, ubah, dan hapus.
// Tombol ubah hanya untuk `master:manage`; server tetap memeriksa setiap aksi.
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { pageLocally, useCursorPager } from "@/shared/lib/cursor";
import { BulkActionDialog } from "@/shared/ui/bulk-action-dialog";
import { BulkSelectControls, useSelection, type Selection } from "@/shared/ui/bulk-select";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { HorizontalDotsIcon } from "@/shared/ui/icons";
import { Input } from "@/shared/ui/input";

import type { MasterEntity } from "../entities";
import { masterKeys, useMasterList, useMasterMutation } from "../queries";

import { MasterFormDialog } from "./MasterFormDialog";

type Action<T> =
  { kind: "create" } | { kind: "edit"; row: T } | { kind: "delete"; row: T } | { kind: "bulk" };

const actions = {
  create: <T,>(): Action<T> => ({ kind: "create" }),
  edit: <T,>(row: T): Action<T> => ({ kind: "edit", row }),
  delete: <T,>(row: T): Action<T> => ({ kind: "delete", row }),
  bulk: <T,>(): Action<T> => ({ kind: "bulk" }),
};

function RowActions<T extends { id: string }>({
  entity,
  row,
  onAction,
  onActivate,
}: {
  entity: MasterEntity<T>;
  row: T;
  onAction: (action: Action<T>) => void;
  onActivate: (row: T) => void;
}) {
  const { t } = useTranslation();
  const deletable = entity.deletable?.(row) ?? true;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={<Button variant="ghost" size="icon-sm" />}
        aria-label={t("master.actions.open", { name: entity.label(row) })}
      >
        <HorizontalDotsIcon aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem onClick={() => onAction(actions.edit(row))}>
          {t("master.actions.edit")}
        </DropdownMenuItem>
        {entity.activate?.can(row) ? (
          <DropdownMenuItem onClick={() => onActivate(row)}>
            {t("master.actions.activate")}
          </DropdownMenuItem>
        ) : null}
        <DropdownMenuItem
          variant="destructive"
          disabled={!deletable}
          onClick={() => onAction(actions.delete(row))}
        >
          {t("master.actions.delete")}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function useColumns<T extends { id: string }>(
  entity: MasterEntity<T>,
  canManage: boolean,
  selection: Selection,
  onAction: (action: Action<T>) => void,
  onActivate: (row: T) => void,
) {
  const { t } = useTranslation();
  return useMemo(() => {
    const col = dataColumns<T>();
    const select = selection.active
      ? [
          col.display({
            id: "select",
            header: () => <span className="sr-only">{t("common.bulk.column")}</span>,
            cell: ({ row }) => (
              <Checkbox
                aria-label={t("common.bulk.select_row", { name: entity.label(row.original) })}
                checked={selection.selected.has(row.original.id)}
                onCheckedChange={(checked) => selection.toggle(row.original.id, checked)}
              />
            ),
          }),
        ]
      : [];
    const fields = entity.columns.map((spec) =>
      col.display({
        id: spec.field,
        header: () => t(`master.fields.${spec.field}`),
        cell: ({ row }) => spec.cell(row.original),
      }),
    );
    const actions = canManage
      ? [
          col.display({
            id: "actions",
            header: () => <span className="sr-only">{t("master.actions.column")}</span>,
            cell: ({ row }) => (
              <RowActions
                entity={entity}
                row={row.original}
                onAction={onAction}
                onActivate={onActivate}
              />
            ),
          }),
        ]
      : [];
    return col.columns([...select, ...fields, ...actions]);
  }, [entity, canManage, selection, onAction, onActivate, t]);
}

export function MasterTab<T extends { id: string }>({ entity }: { entity: MasterEntity<T> }) {
  const { t } = useTranslation();
  const canManage = useCan("master:manage");
  const client = useQueryClient();
  const list = useMasterList(entity);
  const pager = useCursorPager();
  const selection = useSelection();
  const [query, setQuery] = useState("");
  const [action, setAction] = useState<Action<T> | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const close = () => setAction(null);

  const remove = useMasterMutation(entity.key, (id: string) => entity.remove(id));
  const activate = useMasterMutation(entity.key, (row: T) =>
    entity.activate ? entity.activate.run(row) : Promise.resolve(),
  );

  const items = list.data ?? [];
  const needle = query.trim().toLowerCase();
  const filtered = needle
    ? items.filter((row) => entity.searchText(row).toLowerCase().includes(needle))
    : items;
  const page = pageLocally(filtered, pager);
  const visibleIds = filtered.map((row) => row.id);
  const { retain } = selection;
  const ids = items.map((row) => row.id).join(",");

  // Item yang sudah dihapus dibuang dari pilihan; halaman kosong di belakang kembali ke awal.
  useEffect(() => {
    retain(ids ? ids.split(",") : []);
  }, [ids, retain]);
  const emptyPage = page.rows.length === 0 && pager.canPrev;
  const { reset } = pager;
  useEffect(() => {
    if (emptyPage) reset();
  }, [emptyPage, reset]);

  const { mutate: mutateActivate } = activate;
  const runActivate = useCallback(
    (row: T) => {
      setNotice(null);
      mutateActivate(row, { onError: (error) => setNotice(errorMessage(error)) });
    },
    [mutateActivate],
  );
  const columns = useColumns(entity, canManage, selection, setAction, runActivate);
  const selectedItems = items
    .filter((row) => selection.selected.has(row.id))
    .map((row) => ({ id: row.id, label: entity.label(row) }));

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Input
          type="search"
          className="max-w-xs"
          aria-label={t("master.search", { entity: t(`master.entity.${entity.key}`) })}
          placeholder={t("master.search", { entity: t(`master.entity.${entity.key}`) })}
          value={query}
          onChange={(event) => {
            setQuery(event.target.value);
            pager.reset();
          }}
        />
        {canManage ? (
          <div className="flex flex-wrap items-center gap-3">
            <BulkSelectControls selection={selection} visibleIds={visibleIds}>
              <Button
                variant="destructive"
                disabled={selection.selected.size === 0}
                onClick={() => setAction(actions.bulk<T>())}
              >
                {t("master.bulk.open")}
              </Button>
            </BulkSelectControls>
            <Button onClick={() => setAction(actions.create<T>())}>
              {t("master.actions.create")}
            </Button>
          </div>
        ) : null}
      </div>
      {notice ? (
        <p role="alert" className="text-sm text-destructive">
          {notice}
        </p>
      ) : null}
      <DataTable
        caption={t(`master.tabs.${entity.key}`)}
        columns={columns}
        data={page.rows}
        getRowId={(row) => row.id}
        loading={list.isPending}
        error={list.error ? errorMessage(list.error) : null}
        onRetry={() => void list.refetch()}
        emptyText={needle ? t("master.empty_search") : t("master.empty")}
        pagination={{ pager, nextCursor: page.nextCursor }}
      />

      {action?.kind === "create" ? (
        <MasterFormDialog entity={entity} item={null} onClose={close} />
      ) : null}
      {action?.kind === "edit" ? (
        <MasterFormDialog entity={entity} item={action.row} onClose={close} />
      ) : null}
      {action?.kind === "delete" ? (
        <ConfirmDialog
          open
          destructive
          title={t("master.delete.title", { name: entity.label(action.row) })}
          description={t("master.delete.description")}
          confirmLabel={t("master.delete.confirm")}
          pending={remove.isPending}
          error={remove.error ? errorMessage(remove.error) : null}
          onConfirm={() => remove.mutate(action.row.id, { onSuccess: close })}
          onCancel={() => {
            remove.reset();
            close();
          }}
        />
      ) : null}
      {action?.kind === "bulk" ? (
        <BulkActionDialog
          items={selectedItems}
          texts={{
            title: t("master.bulk.title", { total: selectedItems.length }),
            description: t("master.bulk.description"),
            confirmCheck: t("master.bulk.confirm_check", { total: selectedItems.length }),
            confirm: t("master.bulk.confirm"),
            resultTitle: t("master.bulk.result_title"),
            resultSummary: (result) => t("master.bulk.result_summary", result),
          }}
          destructive
          run={entity.remove}
          onDone={(result) => {
            selection.setMany(result.processed, false);
            void client.invalidateQueries({ queryKey: masterKeys.list(entity.key) });
          }}
          onClose={close}
        />
      ) : null}
    </div>
  );
}
