// Import soal dari Word dan Excel (PRD QB-08, QB-09, QB-13; Q-136, Q-137, Q-154, Q-155 opsi a): berkas
// dibaca di browser, masalahnya tampil sebelum ada yang dikirim, dan bagian Word yang tidak terbaca
// serta duplikat menunggu keputusan pengguna.
import { useMutation } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { fieldErrors } from "@/shared/lib/form";
import { useJob } from "@/shared/lib/import-job";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { JobStatus } from "@/shared/ui/import-dialog";
import { Input } from "@/shared/ui/input";

import { type BulkBody, importQuestions, uploadMedia } from "../api";
import {
  createWordTemplate,
  DOCX_MIME,
  DocxError,
  type DocxImport,
  ImageUploadError,
  parseQuestionDocument,
  uploadImages,
  withMedia,
} from "../docx-import";
import { bankKeys } from "../queries";
import {
  createQuestionTemplate,
  parseQuestionWorkbook,
  WorkbookError,
  XLSX_MIME,
} from "../xlsx-import";

const FILE_ID = "question-file";
const ACCEPT = ".docx,.xlsx";
/** Nama berkas Word mengikuti FE §18. */
const TEMPLATES = {
  word: { name: "Template_Import_Soal.docx", type: DOCX_MIME, create: createWordTemplate },
  excel: { name: "template-import-soal.xlsx", type: XLSX_MIME, create: createQuestionTemplate },
};

interface Duplicate {
  number: number;
  match: "exact" | "similar";
  existing_number: number | null;
  file_number: number | null;
}

/** `details` galat yang menunggu keputusan atau perbaikan pengguna. */
const listIn = <T,>(error: unknown, code: string, key: string): T[] =>
  error instanceof ApiError && error.code === code && Array.isArray(error.details[key])
    ? (error.details[key] as T[])
    : [];

async function downloadTemplate(format: keyof typeof TEMPLATES) {
  const { name, type, create } = TEMPLATES[format];
  const url = URL.createObjectURL(new Blob([await create()], { type }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  // Unduhan sudah mengambil isinya setelah giliran ini selesai.
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

const downloadWord = () => void downloadTemplate("word");
const downloadExcel = () => void downloadTemplate("excel");

function Problems({ items }: { items: readonly string[] }) {
  const { t } = useTranslation();
  return (
    <div role="alert" className="flex flex-col gap-1 text-sm">
      <p className="font-medium text-destructive">{t("question_bank.import.problems")}</p>
      <ul
        aria-label={t("question_bank.import.problems")}
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        className="max-h-60 list-disc overflow-y-auto rounded-lg border border-border py-2 pr-3 pl-7 outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        {items.map((item, index) => (
          <li key={index}>{item}</li>
        ))}
      </ul>
    </div>
  );
}

export default function ImportQuestionsDialog({
  packageId,
  onClose,
}: {
  packageId: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [file, setFile] = useState<File | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [rowProblems, setRowProblems] = useState<string[]>([]);
  const [body, setBody] = useState<BulkBody | null>(null);
  const [reading, setReading] = useState(false);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [partial, setPartial] = useState<DocxImport | null>(null);
  const [uploaded, setUploaded] = useState<{ done: number; total: number } | null>(null);
  /** Gambar yang sudah diunggah dari berkas terpilih; dipakai lagi bila import diulang. */
  const mediaIds = useRef(new Map<string, string>());
  const closing = useRef(new AbortController());
  useEffect(() => {
    const controller = new AbortController();
    closing.current = controller;
    return () => controller.abort();
  }, []);
  const [jobId, setJobId] = useState<string | null>(null);
  const [duplicates, setDuplicates] = useState<Duplicate[]>([]);
  const send = useMutation({
    // Kunci baru per keputusan: isi body berbeda untuk setiap `duplicate_mode`.
    mutationFn: (request: BulkBody) => importQuestions(packageId, request, crypto.randomUUID()),
    onSuccess: setJobId,
    onError: (error) => setDuplicates(listIn<Duplicate>(error, "duplicates", "duplicates")),
  });
  const { job, jobError, ended } = useJob(jobId, bankKeys.questions(packageId));

  const numbers = {
    missing: listIn<number>(send.error, "missing_answer_key", "numbers"),
    twins: listIn<number>(send.error, "duplicate_options", "numbers"),
  };
  const serverProblems = fieldErrors(send.error).flatMap(({ field, code }) => {
    const match = /^questions\[(\d+)\]\.(.+)$/.exec(field);
    if (!match) return [];
    return t("question_bank.import.question_problem", {
      number: Number(match[1]) + 1,
      field: match[2],
      reason: t(`common.validation.${code}`, { defaultValue: t("common.validation.invalid") }),
    });
  });
  if (numbers.missing.length) {
    serverProblems.push(
      t("question_bank.import.missing_key", { numbers: numbers.missing.join(", ") }),
    );
  }
  if (numbers.twins.length) {
    serverProblems.push(t("question_bank.import.twins", { numbers: numbers.twins.join(", ") }));
  }
  const problems = rowProblems.length ? rowProblems : serverProblems;

  const clearErrors = () => {
    setFileError(null);
    setUploadError(null);
    setRowProblems([]);
    send.reset();
  };
  const pick = (next: File | null) => {
    clearErrors();
    setFile(next);
    setBody(null);
    mediaIds.current = new Map();
  };
  const submit = (request: BulkBody) => {
    setBody(request);
    send.mutate(request);
  };
  const sendDocument = async ({ questions, images }: DocxImport) => {
    const { signal } = closing.current;
    const total = images.size;
    if (total) {
      await uploadImages(images, mediaIds.current, uploadMedia, {
        signal,
        onProgress: (done) => setUploaded({ done, total }),
      });
    }
    // Dialog ditutup selama mengunggah = batal; soalnya tidak boleh tetap terkirim.
    if (signal.aborted) return;
    submit({ format: "docx", questions: withMedia(questions, mediaIds.current) });
  };
  const readDocument = async (source: File) => {
    const parsed = await parseQuestionDocument(source);
    if (parsed.problems.length) {
      setRowProblems(
        parsed.problems.map(({ number, snippet, code }) =>
          t("question_bank.import.document_problem", {
            number,
            snippet,
            reason: t(`question_bank.import.document_codes.${code}`),
          }),
        ),
      );
    } else if (!parsed.questions.length) setFileError("no_questions");
    else if (parsed.skipped.length) setPartial(parsed);
    else await sendDocument(parsed);
  };
  const readWorkbook = async (source: File) => {
    const parsed = await parseQuestionWorkbook(source);
    if (!parsed.ok) {
      setRowProblems(
        parsed.errors.map(({ row, field, code }) =>
          t("question_bank.import.row_problem", {
            row,
            field,
            reason: t(`question_bank.import.row_codes.${code}`),
          }),
        ),
      );
    } else if (!parsed.body.questions.length) setFileError("no_questions");
    else submit(parsed.body);
  };
  const work = async (task: () => Promise<void>) => {
    clearErrors();
    setReading(true);
    try {
      await task();
    } catch (error) {
      if (error instanceof ImageUploadError) {
        const [refusal] = fieldErrors(error.cause);
        const reason = refusal
          ? t(`common.validation.${refusal.code}`, { defaultValue: t("common.validation.invalid") })
          : errorMessage(error.cause);
        setUploadError(t("question_bank.import.image_failed", { number: error.number, reason }));
      } else {
        const unreadable = error instanceof WorkbookError || error instanceof DocxError;
        setFileError(unreadable ? "type_not_allowed" : "invalid");
      }
    } finally {
      setReading(false);
      setUploaded(null);
    }
  };
  const read = () => {
    if (!file) return setFileError("required");
    const reader = /\.docx$/i.test(file.name) ? readDocument : readWorkbook;
    void work(() => reader(file));
  };
  const importReadable = () => {
    if (!partial) return;
    setPartial(null);
    void work(() => sendDocument(partial));
  };
  const decide = (mode: "skip" | "all") => {
    if (body) send.mutate({ ...body, duplicate_mode: mode });
  };
  const importAll = () => decide("all");
  const skipDuplicates = () => decide("skip");
  const busy = reading || send.isPending;

  const place = ({ existing_number, file_number }: Duplicate) =>
    existing_number === null
      ? t("question_bank.import.in_file", { number: file_number ?? 0 })
      : t("question_bank.import.in_package", { number: existing_number });

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>{t("question_bank.import.title")}</DialogTitle>
          <DialogDescription>
            {t(
              duplicates.length
                ? "question_bank.import.duplicates_description"
                : partial
                  ? "question_bank.import.partial_description"
                  : "question_bank.import.description",
              { total: partial?.questions.length ?? 0 },
            )}
          </DialogDescription>
        </DialogHeader>

        {jobId ? (
          <>
            {job ? (
              <JobStatus
                job={job}
                fieldHeader={t("question_bank.import.field")}
                counts={{
                  created: t("question_bank.import.created"),
                  failed: t("question_bank.import.not_saved"),
                }}
                failedText={t("question_bank.import.failed")}
              />
            ) : jobError ? (
              <p role="alert" className="text-sm text-destructive">
                {errorMessage(jobError)}
              </p>
            ) : (
              <p role="status" className="text-sm text-muted-foreground">
                {t("common.status.loading")}
              </p>
            )}
            {ended || jobError ? null : (
              <p className="text-xs text-muted-foreground">
                {t("question_bank.import.background")}
              </p>
            )}
            <DialogFooter>
              <Button onClick={onClose}>{t("common.actions.close")}</Button>
            </DialogFooter>
          </>
        ) : duplicates.length ? (
          <>
            <ul
              aria-label={t("question_bank.import.duplicates")}
              // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
              tabIndex={0}
              className="flex max-h-72 flex-col gap-1 overflow-y-auto rounded-lg border border-border p-3 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              {duplicates.map((item) => (
                <li key={item.number}>
                  {t(`question_bank.import.match.${item.match}`, {
                    number: item.number,
                    place: place(item),
                  })}
                </li>
              ))}
            </ul>
            <DialogFooter>
              <Button variant="outline" disabled={busy} onClick={onClose}>
                {t("common.actions.cancel")}
              </Button>
              <Button variant="outline" disabled={busy} onClick={importAll}>
                {t("question_bank.import.import_all")}
              </Button>
              <Button disabled={busy} onClick={skipDuplicates}>
                {t("question_bank.import.skip")}
              </Button>
            </DialogFooter>
          </>
        ) : partial ? (
          <>
            <ul
              aria-label={t("question_bank.import.unread")}
              // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
              tabIndex={0}
              className="flex max-h-72 list-disc flex-col gap-1 overflow-y-auto rounded-lg border border-border py-3 pr-3 pl-7 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
            >
              {partial.skipped.map((snippet, index) => (
                <li key={index}>{snippet}</li>
              ))}
            </ul>
            <DialogFooter>
              <Button variant="outline" onClick={onClose}>
                {t("common.actions.cancel")}
              </Button>
              <Button onClick={importReadable}>{t("question_bank.import.import_readable")}</Button>
            </DialogFooter>
          </>
        ) : (
          <form
            noValidate
            className="flex flex-col gap-4"
            onSubmit={(event) => {
              event.preventDefault();
              read();
            }}
          >
            <div className="flex flex-wrap gap-2">
              <Button variant="outline" onClick={downloadWord}>
                {t("question_bank.import.template_word")}
              </Button>
              <Button variant="outline" onClick={downloadExcel}>
                {t("question_bank.import.template")}
              </Button>
            </div>
            <FormField id={FILE_ID} label={t("common.import.file")} error={fileError ?? undefined}>
              <Input
                id={FILE_ID}
                type="file"
                accept={ACCEPT}
                disabled={busy}
                aria-required
                aria-invalid={Boolean(fileError)}
                aria-describedby={describedBy(FILE_ID, { error: fileError })}
                onChange={(event) => pick(event.target.files?.[0] ?? null)}
              />
            </FormField>
            {uploaded ? (
              <p role="status" className="text-sm text-muted-foreground">
                {t("question_bank.import.uploading", uploaded)}
              </p>
            ) : null}
            {problems.length ? <Problems items={problems} /> : null}
            {uploadError || (send.error && !problems.length) ? (
              <p role="alert" className="text-sm text-destructive">
                {uploadError ?? errorMessage(send.error)}
              </p>
            ) : null}
            <DialogFooter>
              <Button variant="outline" onClick={onClose}>
                {t("common.actions.cancel")}
              </Button>
              <Button type="submit" disabled={busy}>
                {busy ? t("question_bank.import.checking") : t("common.import.submit")}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  );
}
