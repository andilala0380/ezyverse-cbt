// Daftar ujian (PRD EXM-01; Q-139 opsi a): judul, mapel, jenis ujian, durasi, jumlah soal, dan
// token, ber-cursor dari server. Buat dengan `exams:create`, hapus dengan `exams:delete`, pantau
// dengan `exams:monitor`, laporan pelanggaran dengan `violations:view`; server tetap memeriksa cakupan setiap ujian (ABAC-02).
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { useCursorPager } from "@/shared/lib/cursor";
import { Button, buttonVariants } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { HorizontalDotsIcon } from "@/shared/ui/icons";

import type { CodedItem, Exam } from "../api";
import { useDeleteExam, useExamOptions, useExams } from "../queries";

const NO_ITEMS: CodedItem[] = [];
const EXAMS_PATH = "/admin/exams";
const examPath = (id: string) => `${EXAMS_PATH}/${id}`;

function RowActions({
  exam,
  canDelete,
  canMonitor,
  canReport,
  onDelete,
}: {
  exam: Exam;
  canDelete: boolean;
  canMonitor: boolean;
  canReport: boolean;
  onDelete: (exam: Exam) => void;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  return (
    <div className="flex items-center justify-end gap-2">
      {canMonitor ? (
        <Link
          to={`${examPath(exam.id)}/monitoring`}
          aria-label={t("exams.actions.monitor_exam", { name: exam.title })}
          className={buttonVariants({ variant: "outline", size: "sm" })}
        >
          {t("exams.actions.monitor")}
        </Link>
      ) : null}
      <DropdownMenu>
        <DropdownMenuTrigger
          render={<Button variant="ghost" size="icon-sm" />}
          aria-label={t("exams.actions.open", { name: exam.title })}
        >
          <HorizontalDotsIcon aria-hidden="true" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem onClick={() => void navigate(examPath(exam.id))}>
            {t("exams.actions.edit")}
          </DropdownMenuItem>
          {canReport ? (
            <DropdownMenuItem onClick={() => void navigate(`${examPath(exam.id)}/violations`)}>
              {t("exams.actions.violations")}
            </DropdownMenuItem>
          ) : null}
          {canDelete ? (
            <DropdownMenuItem variant="destructive" onClick={() => onDelete(exam)}>
              {t("exams.actions.delete")}
            </DropdownMenuItem>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

function useColumns(
  subjects: readonly CodedItem[],
  examTypes: readonly CodedItem[],
  canDelete: boolean,
  canMonitor: boolean,
  canReport: boolean,
  onDelete: (exam: Exam) => void,
) {
  const { t } = useTranslation();
  return useMemo(() => {
    const subjectName = new Map(subjects.map((item) => [item.id, item.name]));
    const typeName = new Map(examTypes.map((item) => [item.id, item.name]));
    const col = dataColumns<Exam>();
    return col.columns([
      col.accessor("title", {
        header: () => t("exams.fields.title"),
        cell: ({ row }) => (
          <Link
            to={examPath(row.original.id)}
            className="font-medium text-foreground underline-offset-4 hover:underline"
          >
            {row.original.title}
          </Link>
        ),
      }),
      col.accessor("subject_id", {
        header: () => t("exams.fields.subject"),
        cell: ({ getValue }) => subjectName.get(getValue()) ?? "–",
      }),
      col.accessor("exam_type_id", {
        header: () => t("exams.fields.exam_type"),
        cell: ({ getValue }) => typeName.get(getValue()) ?? "–",
      }),
      col.accessor("duration_minutes", {
        header: () => t("exams.fields.duration_minutes"),
        cell: ({ getValue }) => t("exams.minutes", { total: getValue() }),
      }),
      col.accessor("question_count", {
        header: () => t("exams.fields.question_count"),
      }),
      col.accessor("token", {
        header: () => t("exams.fields.token"),
        cell: ({ getValue }) => <span className="font-mono tracking-widest">{getValue()}</span>,
      }),
      col.display({
        id: "actions",
        header: () => <span className="sr-only">{t("exams.actions.column")}</span>,
        cell: ({ row }) => (
          <RowActions
            exam={row.original}
            canDelete={canDelete}
            canMonitor={canMonitor}
            canReport={canReport}
            onDelete={onDelete}
          />
        ),
      }),
    ]);
  }, [subjects, examTypes, canDelete, canMonitor, canReport, onDelete, t]);
}

export default function ExamsPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const canCreate = useCan("exams:create");
  const canDelete = useCan("exams:delete");
  const canMonitor = useCan("exams:monitor");
  const canReport = useCan("violations:view");
  const pager = useCursorPager();
  const exams = useExams({ pageSize: pager.pageSize, cursor: pager.cursor });
  const { subjects, examTypes } = useExamOptions();
  const remove = useDeleteExam();
  const [deleting, setDeleting] = useState<Exam | null>(null);
  const columns = useColumns(
    subjects.data ?? NO_ITEMS,
    examTypes.data ?? NO_ITEMS,
    canDelete,
    canMonitor,
    canReport,
    setDeleting,
  );
  const close = () => {
    remove.reset();
    setDeleting(null);
  };

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-title-lg font-semibold text-foreground">{t("exams.title")}</h1>
        {canCreate ? (
          <Button onClick={() => void navigate(`${EXAMS_PATH}/new`)}>
            {t("exams.actions.create")}
          </Button>
        ) : null}
      </div>
      <DataTable
        caption={t("exams.title")}
        columns={columns}
        data={exams.data?.items ?? []}
        getRowId={(exam) => exam.id}
        loading={exams.isPending}
        error={exams.error ? errorMessage(exams.error) : null}
        onRetry={() => void exams.refetch()}
        emptyText={t("exams.empty")}
        pagination={{ pager, nextCursor: exams.data?.next_cursor ?? null }}
      />
      {deleting ? (
        <ConfirmDialog
          open
          destructive
          title={t("exams.delete.title", { name: deleting.title })}
          description={t("exams.delete.description")}
          confirmLabel={t("exams.delete.confirm")}
          pending={remove.isPending}
          error={remove.error ? errorMessage(remove.error) : null}
          onConfirm={() => remove.mutate(deleting.id, { onSuccess: close })}
          onCancel={close}
        />
      ) : null}
    </section>
  );
}
