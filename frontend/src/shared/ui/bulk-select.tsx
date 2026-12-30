// `BulkSelectControls` dan `SelectAllButton` (FE §16; PRD MST-10, v1.4.0): *Pilih Banyak* membuka
// *Pilih Semua* + *Batal*. *Pilih Semua* berlaku untuk hasil pencarian saat ini; pilihan yang
// tersembunyi oleh pencarian tetap terpilih.
import { useCallback, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";

export type Selection = ReturnType<typeof useSelection>;

/** Mode Pilih Banyak dan ID terpilih; `initial` terpilih sejak awal. */
export function useSelection(initial?: readonly string[]) {
  const [active, setActive] = useState(false);
  const [selected, setSelected] = useState<ReadonlySet<string>>(() => new Set(initial));

  const setMany = useCallback((ids: readonly string[], on: boolean) => {
    setSelected((current) => {
      const next = new Set(current);
      for (const id of ids) {
        if (on) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  }, []);

  return useMemo(
    () => ({
      active,
      selected,
      start: () => setActive(true),
      cancel: () => {
        setActive(false);
        setSelected(new Set());
      },
      toggle: (id: string, on: boolean) => setMany([id], on),
      setMany,
      /** Membuang ID yang tidak ada lagi di daftar (misalnya setelah dihapus). */
      retain: (ids: readonly string[]) =>
        setSelected((current) => {
          const keep = new Set(ids);
          const next = new Set([...current].filter((id) => keep.has(id)));
          return next.size === current.size ? current : next;
        }),
    }),
    [active, selected, setMany],
  );
}

/**
 * `useSelection` untuk daftar ber-cursor: baris terpilih diingat, sehingga pilihan di halaman lain
 * tetap punya data. `rows` = halaman yang sedang tampil.
 */
export function useRowSelection<T extends { id: string }>(rows: readonly T[]) {
  const selection = useSelection();
  const [picked, setPicked] = useState<ReadonlyMap<string, T>>(() => new Map());
  const { setMany: mark } = selection;

  const setMany = useCallback(
    (ids: readonly string[], on: boolean) => {
      mark(ids, on);
      if (!on) return;
      setPicked((current) => {
        const next = new Map(current);
        for (const row of rows) if (ids.includes(row.id)) next.set(row.id, row);
        return next;
      });
    },
    [mark, rows],
  );

  return useMemo(() => {
    const latest = new Map(rows.map((row) => [row.id, row]));
    const items = [...selection.selected].flatMap((id) => latest.get(id) ?? picked.get(id) ?? []);
    return {
      ...selection,
      setMany,
      toggle: (id: string, on: boolean) => setMany([id], on),
      items,
    };
  }, [selection, setMany, rows, picked]);
}

/** Kotak centang tiga keadaan (kosong, sebagian, semua) atas `visibleIds`. */
export function SelectAllButton({
  visibleIds,
  selected,
  onChange,
}: {
  visibleIds: readonly string[];
  selected: ReadonlySet<string>;
  onChange: (ids: readonly string[], on: boolean) => void;
}) {
  const { t } = useTranslation();
  const count = visibleIds.filter((id) => selected.has(id)).length;
  const all = visibleIds.length > 0 && count === visibleIds.length;
  return (
    <label className="flex items-center gap-2 text-sm">
      <Checkbox
        checked={all}
        indeterminate={count > 0 && !all}
        disabled={visibleIds.length === 0}
        onCheckedChange={() => onChange(visibleIds, !all)}
      />
      {t("common.bulk.select_all", { total: visibleIds.length })}
    </label>
  );
}

/** Tombol *Pilih Banyak*; saat aktif: *Pilih Semua*, jumlah terpilih, aksi massal, dan *Batal*. */
export function BulkSelectControls({
  selection,
  visibleIds,
  children,
}: {
  selection: Selection;
  visibleIds: readonly string[];
  /** Tombol aksi massal; ditampilkan saat mode Pilih Banyak aktif. */
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  if (!selection.active) {
    return (
      <Button variant="outline" onClick={selection.start}>
        {t("common.bulk.open")}
      </Button>
    );
  }
  return (
    <div className="flex flex-wrap items-center gap-3">
      <SelectAllButton
        visibleIds={visibleIds}
        selected={selection.selected}
        onChange={selection.setMany}
      />
      <span className="text-sm text-muted-foreground" aria-live="polite">
        {t("common.bulk.selected", { total: selection.selected.size })}
      </span>
      {children}
      <Button variant="ghost" onClick={selection.cancel}>
        {t("common.actions.cancel")}
      </Button>
    </div>
  );
}
