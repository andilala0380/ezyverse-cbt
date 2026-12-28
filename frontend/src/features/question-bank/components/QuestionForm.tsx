// Editor soal (PRD QB-03, QB-04, QB-05, QB-07; Q-154 opsi a). Soal baru: *Simpan & Tambah*
// mengosongkan isian, sedangkan tipe dan wacana tetap terpilih.
import { useDeferredValue, useEffect, useState } from "react";
import { Controller, type FieldPath, useForm, useWatch } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { Link, useBlocker, useNavigate } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { zodResolver } from "@/shared/lib/form";
import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { OptionSelect } from "@/shared/ui/option-select";
import { SearchableSelect } from "@/shared/ui/searchable-select";
import { toast } from "@/shared/ui/toast";

import type { Passage, Question, QuestionPackage } from "../api";
import { MarkdownEditor } from "../editor/MarkdownEditor";
import { useMediaUploads } from "../editor/use-media-uploads";
import { useSaveQuestion } from "../queries";
import {
  emptyQuestion,
  questionBody,
  QUESTION_TYPES,
  questionSchema,
  type QuestionType,
  type QuestionValues,
  serverErrors,
  valuesOf,
} from "../schema";
import { AnswerFields } from "./AnswerFields";
import { PassagesDialog } from "./PassagesDialog";
import { PreviewPanel } from "./PreviewPanel";
import { QuestionView } from "./QuestionView";

const PREVIEW_ID = "question-preview";
const WEIGHT_ID = "question-weight";
const PASSAGE_ID = "question-passage";
const DECIMAL = "decimal";
const NO_MEDIA = {};

export function QuestionForm({
  pkg,
  question,
  passages,
  canRemovePassages,
  backTo,
}: {
  pkg: QuestionPackage;
  /** `null` = soal baru. */
  question: Question | null;
  passages: readonly Passage[];
  canRemovePassages: boolean;
  /** Alamat daftar soal, dengan filternya. */
  backTo: string;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const save = useSaveQuestion(pkg.id, question?.id);
  const uploads = useMediaUploads(question?.media ?? NO_MEDIA);
  const truth = [t("question_bank.truth.true"), t("question_bank.truth.false")] as const;
  const form = useForm<QuestionValues>({
    resolver: zodResolver(questionSchema),
    defaultValues: question ? valuesOf(question, truth) : emptyQuestion(truth),
  });
  const { isDirty } = form.formState;
  const values = useDeferredValue(useWatch({ control: form.control }) as QuestionValues);
  const [generalError, setGeneralError] = useState<string | null>(null);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [passageDialog, setPassageDialog] = useState<"list" | "new" | null>(null);
  const [done, setDone] = useState(false);
  /** Berganti setiap soal baru tersimpan, agar editor soal berikutnya mulai bersih. */
  const [round, setRound] = useState(0);

  const blocker = useBlocker(
    ({ currentLocation, nextLocation }) =>
      isDirty && currentLocation.pathname !== nextLocation.pathname,
  );
  useEffect(() => {
    if (!isDirty) return;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [isDirty]);
  // Pindah halaman setelah form di-reset, agar penjaga perubahan tidak menahan.
  useEffect(() => {
    if (done && !isDirty) void navigate(backTo);
  }, [done, isDirty, navigate, backTo]);
  useEffect(() => {
    if (round > 0) form.setFocus("content");
  }, [round, form]);

  const submit = (another: boolean) =>
    form.handleSubmit(async (current) => {
      if (uploads.busy) return;
      setGeneralError(null);
      try {
        const saved = await save.mutateAsync(questionBody(current));
        toast.add({
          title: t("question_bank.question.saved", { number: saved.number }),
          type: "success",
        });
        if (another) {
          form.reset(
            emptyQuestion(truth, {
              type: current.type,
              passage_id: current.passage_id,
              optionCount: current.options.length,
            }),
          );
          setRound((value) => value + 1);
        } else {
          form.reset(current);
          setDone(true);
        }
      } catch (error) {
        const mapped = serverErrors(error, current.type);
        for (const { path, code } of mapped) {
          form.setError(path as FieldPath<QuestionValues>, { type: "server", message: code });
        }
        setGeneralError(mapped.length ? null : errorMessage(error));
      }
    });

  const changeType = (type: QuestionType) => {
    form.setValue("type", type, { shouldDirty: true });
    form.clearErrors();
    if (type !== "multiple_choice") return;
    // PG hanya punya satu kunci; kunci pertama dari PG Kompleks yang dipertahankan.
    const options = form.getValues("options");
    const first = options.findIndex((option) => option.is_correct);
    options.forEach((option, index) => {
      if (option.is_correct && index !== first) {
        form.setValue(`options.${index}.is_correct`, false, { shouldDirty: true });
      }
    });
  };

  const newPassage = () => setPassageDialog("new");
  const managePassages = () => setPassageDialog("list");
  /** Wacana yang dibuat dari sini langsung terpilih. */
  const passageSaved = (saved: Passage) => {
    if (passageDialog !== "new") return;
    form.setValue("passage_id", saved.id, { shouldDirty: true });
    setPassageDialog(null);
  };
  const passage = passages.find((item) => item.id === values.passage_id);
  const waiting = save.isPending
    ? t("question_bank.question.saving")
    : uploads.busy
      ? t("question_bank.editor.waiting")
      : null;

  return (
    <div className={previewOpen ? "xl:pr-108" : undefined}>
      <form
        noValidate
        className="flex flex-col gap-5"
        onSubmit={(event) => void submit(false)(event)}
      >
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div className="flex min-w-0 flex-col gap-1">
            <Link to={backTo} className="text-sm text-muted-foreground hover:text-foreground">
              {t("question_bank.question.back", { name: pkg.name })}
            </Link>
            <h1 className="text-title-lg font-semibold text-foreground">
              {question
                ? t("question_bank.question.edit_title", { number: question.number })
                : t("question_bank.question.create_title")}
            </h1>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button
              variant="outline"
              aria-expanded={previewOpen}
              aria-controls={previewOpen ? PREVIEW_ID : undefined}
              onClick={() => setPreviewOpen((open) => !open)}
            >
              {t("question_bank.preview.title")}
            </Button>
            {question ? null : (
              <Button
                variant="outline"
                disabled={waiting !== null}
                onClick={() => void submit(true)()}
              >
                {t("question_bank.question.save_and_add")}
              </Button>
            )}
            <Button type="submit" disabled={waiting !== null}>
              {waiting ?? t("question_bank.question.save")}
            </Button>
          </div>
        </div>

        {generalError ? (
          <p role="alert" className="text-sm text-destructive">
            {generalError}
          </p>
        ) : null}

        <div className="grid gap-4 sm:grid-cols-[1fr_8rem]">
          <Controller
            control={form.control}
            name="type"
            render={({ field }) => (
              <FormField
                id="question-type"
                label={t("question_bank.fields.type")}
                hint={question ? t("question_bank.question.type_fixed") : undefined}
              >
                <OptionSelect
                  id="question-type"
                  value={field.value}
                  disabled={question !== null}
                  onChange={(value) => changeType(value as QuestionType)}
                  options={QUESTION_TYPES.map((type) => ({
                    value: type,
                    label: t(`common.question_type.${type}`),
                  }))}
                />
              </FormField>
            )}
          />
          <Controller
            control={form.control}
            name="weight"
            render={({ field, fieldState }) => (
              <FormField
                id={WEIGHT_ID}
                label={t("question_bank.fields.weight")}
                error={fieldState.error?.message}
              >
                <Input
                  {...field}
                  id={WEIGHT_ID}
                  inputMode={DECIMAL}
                  aria-required
                  aria-invalid={fieldState.invalid}
                  aria-describedby={describedBy(WEIGHT_ID, { error: fieldState.error })}
                />
              </FormField>
            )}
          />
        </div>

        <Controller
          control={form.control}
          name="passage_id"
          render={({ field, fieldState }) => (
            <FormField
              id={PASSAGE_ID}
              label={t("question_bank.fields.passage")}
              error={fieldState.error?.message}
            >
              <div className="flex flex-wrap gap-2">
                <SearchableSelect
                  id={PASSAGE_ID}
                  className="min-w-60 flex-1"
                  value={field.value || null}
                  onChange={(value) => field.onChange(value ?? "")}
                  options={passages.map((item) => ({ value: item.id, label: item.title }))}
                  placeholder={t("question_bank.question.no_passage")}
                  emptyText={t("question_bank.passages.empty")}
                  invalid={fieldState.invalid}
                  describedBy={describedBy(PASSAGE_ID, { error: fieldState.error })}
                  clearable
                />
                <Button variant="outline" onClick={newPassage}>
                  {t("question_bank.passages.create")}
                </Button>
                <Button variant="outline" onClick={managePassages}>
                  {t("question_bank.passages.manage")}
                </Button>
              </div>
            </FormField>
          )}
        />

        <Controller
          control={form.control}
          name="content"
          render={({ field, fieldState }) => (
            <MarkdownEditor
              key={round}
              id="question-content"
              label={t("question_bank.fields.content")}
              required
              error={fieldState.error?.message}
              value={field.value}
              onChange={field.onChange}
              inputRef={field.ref}
              uploads={uploads}
            />
          )}
        />
        <AnswerFields form={form} uploads={uploads} />
        <Controller
          control={form.control}
          name="explanation"
          render={({ field, fieldState }) => (
            <MarkdownEditor
              key={round}
              id="question-explanation"
              label={t("question_bank.fields.explanation")}
              hint={t("question_bank.question.explanation_hint")}
              error={fieldState.error?.message}
              value={field.value}
              onChange={field.onChange}
              inputRef={field.ref}
              uploads={uploads}
            />
          )}
        />
      </form>

      {previewOpen ? (
        <PreviewPanel id={PREVIEW_ID} onClose={() => setPreviewOpen(false)}>
          <QuestionView values={values} passage={passage} media={uploads.urls} />
        </PreviewPanel>
      ) : null}
      {passageDialog ? (
        <PassagesDialog
          packageId={pkg.id}
          canEdit
          canRemove={canRemovePassages}
          startNew={passageDialog === "new"}
          onClose={() => setPassageDialog(null)}
          onSaved={passageSaved}
        />
      ) : null}
      {blocker.state === "blocked" ? (
        <ConfirmDialog
          open
          destructive
          title={t("common.discard.title")}
          description={t("common.discard.description")}
          confirmLabel={t("common.discard.confirm")}
          onConfirm={() => blocker.proceed()}
          onCancel={() => blocker.reset()}
        />
      ) : null}
    </div>
  );
}
