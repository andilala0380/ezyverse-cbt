// Import soal dari Excel (PRD QB-09, QB-13; Q-136, Q-137, Q-154 opsi a): berkas dibaca di browser,
// galat per baris tampil sebelum ada yang dikirim, dan duplikat menunggu keputusan pengguna.
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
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

import { type BulkBody, importQuestions } from "../api";
import { bankKeys } from "../queries";
import {
  type BulkQuestionsRequest,
  createQuestionTemplate,
  parseQuestionWorkbook,
  WorkbookError,
  XLSX_MIME,
} from "../xlsx-import";

const FILE_ID = "question-file";
const ACCEPT = ".xlsx";
const TEMPLATE_NAME = "template-import-soal.xlsx";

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

async function downloadTemplate() {
  const url = URL.createObjectURL(new Blob([await createQuestionTemplate()], { type: XLSX_MIME }));
  const link = document.createElement("a");
  link.href = url;
  link.download = TEMPLATE_NAME;
  link.click();
  // Unduhan sudah mengambil isinya setelah giliran ini selesai.
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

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
  const [body, setBody] = useState<BulkQuestionsRequest | null>(null);
  const [reading, setReading] = useState(false);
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

  const pick = (next: File | null) => {
    setFile(next);
    setFileError(null);
    setRowProblems([]);
    setBody(null);
    send.reset();
  };
  const read = async () => {
    if (!file) return setFileError("required");
    setReading(true);
    try {
      const parsed = await parseQuestionWorkbook(file);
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
      } else if (!parsed.body.questions.length) {
        setFileError("no_questions");
      } else {
        setBody(parsed.body);
        send.mutate(parsed.body);
      }
    } catch (error) {
      setFileError(error instanceof WorkbookError ? "type_not_allowed" : "invalid");
    } finally {
      setReading(false);
    }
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
                : "question_bank.import.description",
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
        ) : (
          <form
            noValidate
            className="flex flex-col gap-4"
            onSubmit={(event) => {
              event.preventDefault();
              void read();
            }}
          >
            <Button
              variant="outline"
              className="self-start"
              onClick={() => void downloadTemplate()}
            >
              {t("question_bank.import.template")}
            </Button>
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
            {problems.length ? <Problems items={problems} /> : null}
            {send.error && !problems.length ? (
              <p role="alert" className="text-sm text-destructive">
                {errorMessage(send.error)}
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
