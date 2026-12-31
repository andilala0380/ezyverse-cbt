// Laporan Pelanggaran satu ujian (PRD AUD-01; Q-175, Q-176): satu linimasa untuk enam jenis
// kejadian, saringan jenis, kelas, dan peserta, serta ekspor Excel dengan saringan yang sama.
// Akses halaman `violations:view`; ekspor hanya untuk `exports:create` dan diperiksa lagi di server.
import { useMutation } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useParams } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { useCursorPager } from "@/shared/lib/cursor";
import { formatDateTime } from "@/shared/lib/datetime";
import { downloadBlob } from "@/shared/lib/download";
import { Badge } from "@/shared/ui/badge";
import { Button, buttonVariants } from "@/shared/ui/button";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { SearchableSelect } from "@/shared/ui/searchable-select";

import { exportEntries, type Entry, type Kind, type ReportFilter } from "../api";
import { useClasses, useClassStudents, useEntries, useExamTitle } from "../queries";
import { describe, KINDS, statusText } from "../text";

type Student = { id: string; name: string };
type Filters = { kinds: readonly Kind[]; classId: string | null; student: Student | null };

const NO_FILTERS: Filters = { kinds: [], classId: null, student: null };
const NO_ROWS: Entry[] = [];

function toQuery({ kinds, classId, student }: Filters): ReportFilter {
  return {
    kind: kinds.length > 0 ? kinds.join(",") : undefined,
    class_id: classId ?? undefined,
    student_id: student?.id,
  };
}

function useColumns(timeZone: string | undefined, onStudent: (student: Student) => void) {
  const { t, i18n } = useTranslation();
  return useMemo(() => {
    const when = (iso: string) => formatDateTime(iso, timeZone, i18n.language);
    const none = <span className="text-muted-foreground">–</span>;
    const col = dataColumns<Entry>();
    return col.columns([
      col.accessor("at", {
        header: () => t("violations.fields.at"),
        cell: ({ getValue }) => <span className="whitespace-nowrap">{when(getValue())}</span>,
      }),
      col.display({
        id: "student",
        header: () => t("violations.fields.student"),
        cell: ({ row: { original: entry } }) => {
          const { student } = entry;
          if (!student) return t("violations.everyone");
          return (
            <div>
              <Button
                variant="link"
                className="h-auto p-0 text-left whitespace-normal"
                aria-label={t("violations.filter.only_student", { name: student.name })}
                onClick={() => onStudent(student)}
              >
                {student.name}
              </Button>
              <p className="text-xs text-muted-foreground">
                {[student.class_name, student.nisn].filter(Boolean).join(" · ")}
              </p>
            </div>
          );
        },
      }),
      col.accessor("kind", {
        header: () => t("violations.fields.kind"),
        cell: ({ getValue }) => (
          <Badge variant={getValue() === "violation" ? "destructive" : "outline"}>
            {t(`violations.kind.${getValue()}`)}
          </Badge>
        ),
      }),
      col.display({
        id: "description",
        header: () => t("violations.fields.description"),
        cell: ({ row }) => (
          <p className="min-w-48 break-words whitespace-normal">{describe(t, row.original)}</p>
        ),
      }),
      col.display({
        id: "actor",
        header: () => t("violations.fields.actor"),
        cell: ({ row: { original: entry } }) => {
          if (!entry.actor) return none;
          return entry.actor.type === "system" ? t("violations.system") : entry.actor.name;
        },
      }),
      col.display({
        id: "status",
        header: () => t("violations.fields.status"),
        cell: ({ row }) => {
          const text = statusText(t, row.original, when);
          return text ? <p className="min-w-40 break-words whitespace-normal">{text}</p> : none;
        },
      }),
    ]);
  }, [t, i18n.language, timeZone, onStudent]);
}

function KindFilter({
  selected,
  onChange,
}: {
  selected: readonly Kind[];
  onChange: (kinds: Kind[]) => void;
}) {
  const { t } = useTranslation();
  return (
    <div role="group" aria-label={t("violations.filter.kind")} className="flex flex-wrap gap-2">
      {KINDS.map((kind) => {
        const pressed = selected.includes(kind);
        return (
          <Button
            key={kind}
            variant={pressed ? "default" : "outline"}
            size="sm"
            aria-pressed={pressed}
            onClick={() =>
              onChange(KINDS.filter((k) => (k === kind ? !pressed : selected.includes(k))))
            }
          >
            {t(`violations.kind.${kind}`)}
          </Button>
        );
      })}
    </div>
  );
}

function Report({ exam, timeZone }: { exam: string; timeZone: string | undefined }) {
  const { t } = useTranslation();
  const canExport = useCan("exports:create");
  const pager = useCursorPager();
  const { reset } = pager;
  const [filters, setFilters] = useState(NO_FILTERS);
  const classes = useClasses();
  const students = useClassStudents(filters.classId);
  const filter = toQuery(filters);
  const list = useEntries(exam, { filter, pageSize: pager.pageSize, cursor: pager.cursor });
  const download = useMutation({
    mutationFn: () => exportEntries(exam, filter),
    onSuccess: ({ name, blob }) => downloadBlob(name, blob),
  });

  const change = (next: Partial<Filters>) => {
    setFilters((current) => ({ ...current, ...next }));
    download.reset();
    reset();
  };
  // `useState` setter stabil; kolom tabel tidak dibuat ulang di setiap render.
  const [onStudent] = useState(() => (student: Student) => {
    setFilters((current) => ({ ...current, student }));
    reset();
  });
  const columns = useColumns(timeZone, onStudent);

  // Peserta yang dipilih dari tabel ikut menjadi pilihan walaupun kelasnya belum dipilih.
  const { student } = filters;
  const options = (students.data ?? []).map(({ id, name }) => ({ value: id, label: name }));
  if (student && !options.some((option) => option.value === student.id)) {
    options.unshift({ value: student.id, label: student.name });
  }
  const filtered = filters.kinds.length > 0 || filters.classId !== null || student !== null;
  const rows = list.data?.items ?? NO_ROWS;

  return (
    <>
      <KindFilter selected={filters.kinds} onChange={(kinds) => change({ kinds })} />
      <div className="flex flex-wrap items-center gap-3">
        <SearchableSelect
          options={(classes.data ?? []).map((item) => ({ value: item.id, label: item.class_code }))}
          value={filters.classId}
          onChange={(classId) => change({ classId, student: null })}
          label={t("violations.filter.class")}
          placeholder={t("violations.filter.all_classes")}
          emptyText={t("violations.filter.no_classes")}
          clearable
          className="w-full sm:w-44"
        />
        <SearchableSelect
          options={options}
          value={student?.id ?? null}
          onChange={(id) => {
            const found = options.find((option) => option.value === id);
            change({ student: found ? { id: found.value, name: found.label } : null });
          }}
          label={t("violations.filter.student")}
          placeholder={
            filters.classId
              ? t("violations.filter.all_students")
              : t("violations.filter.class_first")
          }
          emptyText={t("violations.filter.no_students")}
          disabled={filters.classId === null && student === null}
          clearable
          className="w-full sm:w-72"
        />
        {canExport ? (
          <Button
            className="sm:ml-auto"
            variant="outline"
            disabled={download.isPending || rows.length === 0}
            onClick={() => download.mutate()}
          >
            {download.isPending ? t("violations.export.pending") : t("violations.export.action")}
          </Button>
        ) : null}
      </div>
      {download.error ? (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(download.error)}
        </p>
      ) : null}
      <DataTable
        caption={t("violations.title")}
        columns={columns}
        data={rows}
        getRowId={(entry) => entry.id}
        loading={list.isPending}
        error={list.error ? errorMessage(list.error) : null}
        onRetry={() => void list.refetch()}
        emptyText={filtered ? t("violations.empty_filtered") : t("violations.empty")}
        pagination={{ pager, nextCursor: list.data?.next_cursor ?? null }}
      />
    </>
  );
}

export default function ViolationsPage({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const title = useExamTitle(id);
  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-title-lg font-semibold text-foreground">{t("violations.title")}</h1>
          <p className="text-sm text-muted-foreground">{title.data}</p>
        </div>
        <Link to="/admin/exams" className={buttonVariants({ variant: "outline" })}>
          {t("violations.back")}
        </Link>
      </div>
      <Report key={id} exam={id} timeZone={timeZone} />
    </section>
  );
}
