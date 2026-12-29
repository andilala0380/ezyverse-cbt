// `DataTable` (FE §7.3, §16; PRD MST-10): TanStack Table v9 (fitur inti), pagination cursor dan
// mode *Semua*, serta status kosong, memuat, dan galat (FE §17). Kolom dibuat dengan
// `dataColumns<T>()` dan harus stabil (konstanta modul atau `useMemo`).
import {
  createColumnHelper,
  tableFeatures,
  useTable,
  type ColumnHelper,
  type RowData,
} from "@tanstack/react-table";
import { useTranslation } from "react-i18next";

import { PAGE_SIZES, type CursorPager, type PageSize } from "@/shared/lib/cursor";
import { Button } from "@/shared/ui/button";
import { OptionSelect } from "@/shared/ui/option-select";
import { Skeleton } from "@/shared/ui/skeleton";
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/shared/ui/table";

const features = tableFeatures({});
export type DataTableFeatures = typeof features;
export type DataColumns<T extends RowData> = ReturnType<
  ColumnHelper<DataTableFeatures, T>["columns"]
>;

export function dataColumns<T extends RowData>(): ColumnHelper<DataTableFeatures, T> {
  return createColumnHelper<DataTableFeatures, T>();
}

/** Pager cursor dan apakah ada halaman berikutnya (`next_cursor` respons terakhir). */
export type DataTablePager = { pager: CursorPager; nextCursor: string | null | undefined };

export function DataTable<T extends RowData>({
  caption,
  columns,
  data,
  getRowId,
  loading,
  error,
  onRetry,
  emptyText,
  pagination,
}: {
  /** Judul tabel untuk pembaca layar. */
  caption: string;
  columns: DataColumns<T>;
  data: readonly T[];
  getRowId: (row: T) => string;
  loading: boolean;
  /** Pesan galat dari server; `null` bila tidak ada. */
  error: string | null;
  onRetry: () => void;
  emptyText: string;
  pagination?: DataTablePager;
}) {
  const { t } = useTranslation();
  const table = useTable({
    features,
    columns,
    data: data as T[],
    getRowId: (row: T) => getRowId(row),
  });
  const span = table.getAllLeafColumns().length;

  let status = null;
  if (loading) {
    status = (
      <TableRow>
        <TableCell colSpan={span}>
          <span className="sr-only">{t("common.status.loading")}</span>
          <div className="flex flex-col gap-2" aria-hidden="true">
            <Skeleton className="h-5 w-full" />
            <Skeleton className="h-5 w-full" />
            <Skeleton className="h-5 w-2/3" />
          </div>
        </TableCell>
      </TableRow>
    );
  } else if (error) {
    status = (
      <TableRow>
        <TableCell colSpan={span} className="py-6 text-center">
          <p role="alert" className="mb-3 text-destructive">
            {error}
          </p>
          <Button variant="outline" size="sm" onClick={onRetry}>
            {t("common.actions.retry")}
          </Button>
        </TableCell>
      </TableRow>
    );
  } else if (data.length === 0) {
    status = (
      <TableRow>
        <TableCell colSpan={span} className="py-6 text-center text-muted-foreground">
          {emptyText}
        </TableCell>
      </TableRow>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="overflow-x-auto rounded-xl border border-border">
        <Table>
          <TableCaption className="sr-only">{caption}</TableCaption>
          <TableHeader>
            {table.getHeaderGroups().map((group) => (
              <TableRow key={group.id}>
                {group.headers.map((header) => (
                  <TableHead key={header.id}>
                    {header.isPlaceholder ? null : <table.FlexRender header={header} />}
                  </TableHead>
                ))}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody>
            {status ??
              table.getRowModel().rows.map((row) => (
                <TableRow key={row.id}>
                  {row.getAllCells().map((cell) => (
                    <TableCell key={cell.id}>
                      <table.FlexRender cell={cell} />
                    </TableCell>
                  ))}
                </TableRow>
              ))}
          </TableBody>
        </Table>
      </div>
      {pagination ? <Pager {...pagination} /> : null}
    </div>
  );
}

/** Tombol halaman, juga untuk daftar yang tidak berbentuk tabel. */
export function Pager({ pager, nextCursor }: DataTablePager) {
  const { t } = useTranslation();
  const options = PAGE_SIZES.map((size) => ({
    value: String(size),
    label: size === "all" ? t("common.table.all") : String(size),
  }));
  return (
    <div className="flex flex-wrap items-center justify-end gap-3 text-sm">
      <span aria-hidden="true" className="text-muted-foreground">
        {t("common.table.rows")}
      </span>
      <OptionSelect
        label={t("common.table.rows")}
        options={options}
        value={String(pager.pageSize)}
        onChange={(value) =>
          pager.setPageSize((value === "all" ? "all" : Number(value)) as PageSize)
        }
      />
      {pager.pageSize === "all" ? null : (
        <>
          <Button variant="outline" size="sm" disabled={!pager.canPrev} onClick={pager.prev}>
            {t("common.table.prev")}
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={!nextCursor}
            onClick={() => nextCursor && pager.next(nextCursor)}
          >
            {t("common.table.next")}
          </Button>
        </>
      )}
    </div>
  );
}
