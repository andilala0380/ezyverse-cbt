// Kelas peserta (PRD EXM-05; Q-139 opsi a): dikelompokkan per tingkat (`grade_level`), dengan
// pencarian, Pilih Semua / Batalkan Pilihan untuk kelas yang tampil, dan pilih semua per tingkat.
// Kelas yang tersembunyi oleh pencarian tetap terpilih.
import { useId, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";

import type { SchoolClass } from "../api";

const collator = new Intl.Collator("id", { numeric: true, sensitivity: "base" });

function groupByGrade(classes: readonly SchoolClass[]) {
  const groups = new Map<number, SchoolClass[]>();
  for (const item of [...classes].sort((a, b) => collator.compare(a.class_code, b.class_code))) {
    groups.set(item.grade_level, [...(groups.get(item.grade_level) ?? []), item]);
  }
  return [...groups.entries()].sort(([a], [b]) => a - b);
}

export function ClassPicker({
  classes,
  value,
  onChange,
  disabled,
  invalid,
  labelledBy,
  describedBy,
}: {
  classes: readonly SchoolClass[];
  value: readonly string[];
  onChange: (ids: string[]) => void;
  disabled?: boolean;
  invalid?: boolean;
  /** Judul field di luar komponen, sebagai nama grup. */
  labelledBy: string;
  describedBy?: string;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [query, setQuery] = useState("");
  const selected = new Set(value);
  const needle = query.trim().toLowerCase();
  const visible = useMemo(
    () =>
      needle
        ? classes.filter((item) =>
            `${item.class_code} ${item.major ?? ""}`.toLowerCase().includes(needle),
          )
        : classes,
    [classes, needle],
  );
  const groups = groupByGrade(visible);

  const setMany = (ids: readonly string[], on: boolean) => {
    const next = new Set(value);
    for (const classId of ids) {
      if (on) next.add(classId);
      else next.delete(classId);
    }
    // Urutan kiriman mengikuti daftar kelas agar nilai form stabil.
    onChange(classes.filter((item) => next.has(item.id)).map((item) => item.id));
  };
  const visibleIds = visible.map((item) => item.id);

  return (
    <div
      className="flex flex-col gap-3 rounded-lg border border-border p-3 data-invalid:border-destructive"
      data-invalid={invalid ? "" : undefined}
      role="group"
      aria-labelledby={labelledBy}
      aria-describedby={describedBy}
    >
      <div className="flex flex-wrap items-center gap-2">
        <Input
          type="search"
          className="max-w-xs"
          aria-label={t("exams.classes.search")}
          placeholder={t("exams.classes.search")}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={disabled || visibleIds.length === 0}
          onClick={() => setMany(visibleIds, true)}
        >
          {t("exams.classes.select_all")}
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={disabled || !visibleIds.some((classId) => selected.has(classId))}
          onClick={() => setMany(visibleIds, false)}
        >
          {t("exams.classes.clear")}
        </Button>
        <span className="text-sm text-muted-foreground" aria-live="polite">
          {t("exams.classes.selected", { total: value.length })}
        </span>
      </div>
      {groups.length === 0 ? (
        <p className="text-sm text-muted-foreground">
          {classes.length ? t("exams.classes.empty_search") : t("exams.classes.empty")}
        </p>
      ) : (
        groups.map(([grade, items]) => {
          const ids = items.map((item) => item.id);
          const count = ids.filter((classId) => selected.has(classId)).length;
          const groupId = `${id}-grade-${grade}`;
          return (
            <fieldset key={grade} className="flex flex-col gap-2">
              <legend className="sr-only">{t("exams.classes.grade", { grade })}</legend>
              <div className="flex items-center gap-2">
                <Checkbox
                  id={groupId}
                  checked={count > 0 && count === ids.length}
                  indeterminate={count > 0 && count < ids.length}
                  disabled={disabled}
                  onCheckedChange={(checked) => setMany(ids, checked)}
                />
                <Label htmlFor={groupId} className="font-semibold">
                  {t("exams.classes.grade_all", { grade, total: ids.length })}
                </Label>
              </div>
              <div className="grid grid-cols-2 gap-2 pl-6 sm:grid-cols-3 lg:grid-cols-5">
                {items.map((item) => {
                  const itemId = `${id}-${item.id}`;
                  return (
                    <div key={item.id} className="flex items-center gap-2">
                      <Checkbox
                        id={itemId}
                        checked={selected.has(item.id)}
                        disabled={disabled}
                        onCheckedChange={(checked) => setMany([item.id], checked)}
                      />
                      <Label htmlFor={itemId} className="font-normal">
                        {item.class_code}
                      </Label>
                    </div>
                  );
                })}
              </div>
            </fieldset>
          );
        })
      )}
    </div>
  );
}
