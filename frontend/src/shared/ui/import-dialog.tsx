// Dialog import berkas (PRD MST-02, MST-03, MST-08; Q-144): keterangan kolom, pilih berkas,
// progres job, lalu jumlah hasil dan tabel baris yang ditolak. Dialog boleh ditutup kapan saja.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { pageLocally, useCursorPager } from "@/shared/lib/cursor";
import { fieldErrors } from "@/shared/lib/form";
import type { ImportJob, Job, JobError } from "@/shared/lib/import-job";
import { Button } from "@/shared/ui/button";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";

/** Satu kolom berkas dan aturannya. */
export type ImportColumn = { name: string; required: boolean; hint: string };

export type ImportSpec = {
  title: string;
  description: string;
  /** Ekstensi untuk `<input accept>`. */
  accept: string;
  maxBytes: number;
  /** Kolom spreadsheet; kosong untuk ZIP foto. */
  columns: readonly ImportColumn[];
  /** Judul kolom `field` di tabel galat. */
  fieldHeader: string;
};

function RowErrors({ errors, fieldHeader }: { errors: JobError[]; fieldHeader: string }) {
  const { t } = useTranslation();
  const pager = useCursorPager();
  const rows = useMemo(() => errors.map((error, index) => ({ ...error, index })), [errors]);
  const columns = useMemo(() => {
    const col = dataColumns<JobError & { index: number }>();
    const reason = (error: JobError) => {
      const byCode = t(`common.import.codes.${error.code}`, { defaultValue: error.code });
      return error.constraint
        ? t(`common.import.constraints.${error.constraint}`, { defaultValue: byCode })
        : byCode;
    };
    return col.columns([
      col.accessor("row", { header: () => t("common.import.row") }),
      col.accessor("field", { header: () => fieldHeader }),
      col.display({
        id: "reason",
        header: () => t("common.import.reason"),
        cell: ({ row }) => <span className="whitespace-normal">{reason(row.original)}</span>,
      }),
    ]);
  }, [t, fieldHeader]);
  const page = pageLocally(rows, pager);
  return (
    <div className="max-h-80 overflow-y-auto">
      <DataTable
        caption={t("common.import.errors")}
        columns={columns}
        data={page.rows}
        getRowId={(row) => String(row.index)}
        loading={false}
        error={null}
        onRetry={() => undefined}
        emptyText=""
        pagination={{ pager, nextCursor: page.nextCursor }}
      />
    </div>
  );
}

const COUNTS = ["created", "updated", "failed"] as const;

type CountKind = (typeof COUNTS)[number];

/** Progres job, lalu jumlah hasil dan baris yang ditolak. */
export function JobStatus({
  job,
  fieldHeader,
  counts,
  failedText,
}: {
  job: Job;
  fieldHeader: string;
  /** Jumlah yang ditampilkan beserta namanya; bawaannya dibuat, diperbarui, dan gagal. */
  counts?: Partial<Record<CountKind, string>>;
  /** Pengganti pesan umum saat job gagal. */
  failedText?: string;
}) {
  const { t } = useTranslation();
  const shown = COUNTS.filter((kind) => !counts || counts[kind] !== undefined);
  const running = job.status === "queued" || job.status === "running";
  return (
    <>
      <p
        role="status"
        className={job.status === "failed" ? "text-sm text-destructive" : "text-sm text-foreground"}
      >
        {job.status === "failed" && failedText
          ? failedText
          : t(`common.import.status.${job.status}`, {
              processed: job.processed,
              total: job.total,
            })}
      </p>
      {running ? (
        <progress
          className="h-2 w-full accent-primary"
          aria-label={t("common.import.progress")}
          value={job.total ? job.processed : undefined}
          max={job.total || 1}
        />
      ) : (
        <dl className="grid grid-cols-3 gap-3 text-sm">
          {shown.map((kind) => (
            <div key={kind} className="rounded-md border border-border px-3 py-2">
              <dt className="text-muted-foreground">
                {counts?.[kind] ?? t(`common.import.counts.${kind}`)}
              </dt>
              <dd className="text-lg font-semibold text-foreground">{job[kind]}</dd>
            </div>
          ))}
        </dl>
      )}
      {!running && job.errors.length ? (
        <RowErrors errors={job.errors} fieldHeader={fieldHeader} />
      ) : null}
    </>
  );
}

export function ImportDialog({
  spec,
  importer,
  onClose,
}: {
  spec: ImportSpec;
  importer: ImportJob;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [localError, setLocalError] = useState<string | null>(null);
  const { file, uploadError } = importer;
  const serverCode = fieldErrors(uploadError).find((error) => error.field === "file")?.code;
  const fileError = localError ?? serverCode;

  const submit = () => {
    if (!file) return setLocalError("required");
    if (file.size > spec.maxBytes) return setLocalError("too_large");
    importer.start();
  };

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{spec.title}</DialogTitle>
          <DialogDescription>{spec.description}</DialogDescription>
        </DialogHeader>
        {importer.started ? (
          <>
            {importer.job ? (
              <JobStatus job={importer.job} fieldHeader={spec.fieldHeader} />
            ) : importer.jobError ? null : (
              <p role="status" className="text-sm text-muted-foreground">
                {t("common.status.loading")}
              </p>
            )}
            {importer.jobError ? (
              <p role="alert" className="text-sm text-destructive">
                {errorMessage(importer.jobError)}
              </p>
            ) : null}
            {importer.ended ? null : (
              <p className="text-xs text-muted-foreground">{t("common.import.background")}</p>
            )}
            <DialogFooter>
              {importer.ended || importer.jobError ? (
                <Button variant="outline" onClick={importer.restart}>
                  {t("common.import.again")}
                </Button>
              ) : null}
              <Button onClick={onClose}>{t("common.actions.close")}</Button>
            </DialogFooter>
          </>
        ) : (
          <form
            noValidate
            className="flex flex-col gap-4"
            onSubmit={(event) => {
              event.preventDefault();
              submit();
            }}
          >
            {spec.columns.length ? (
              <dl
                aria-label={t("common.import.columns")}
                className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm"
              >
                {spec.columns.map((column) => (
                  <div key={column.name} className="contents">
                    <dt className="font-mono text-foreground">{column.name}</dt>
                    <dd className="text-muted-foreground">
                      {column.required ? `${t("common.import.required")} ` : ""}
                      {column.hint}
                    </dd>
                  </div>
                ))}
              </dl>
            ) : null}
            <FormField id="import-file" label={t("common.import.file")} error={fileError}>
              <Input
                id="import-file"
                type="file"
                accept={spec.accept}
                disabled={importer.uploading}
                aria-required
                aria-invalid={Boolean(fileError)}
                aria-describedby={describedBy("import-file", { error: fileError })}
                onChange={(event) => {
                  setLocalError(null);
                  importer.pick(event.target.files?.[0] ?? null);
                }}
              />
            </FormField>
            {uploadError && !serverCode ? (
              <p role="alert" className="text-sm text-destructive">
                {errorMessage(uploadError)}
              </p>
            ) : null}
            <DialogFooter>
              <Button type="button" variant="outline" onClick={onClose}>
                {t("common.actions.cancel")}
              </Button>
              <Button type="submit" disabled={importer.uploading}>
                {importer.uploading ? t("common.import.uploading") : t("common.import.submit")}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}
