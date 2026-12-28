// Isian jawaban per tipe soal (PRD QB-03; Q-126): opsi berkunci, pernyataan benar/salah, dan
// pasangan. Batas jumlah baris mengikuti server.
import type { ReactNode } from "react";
import {
  Controller,
  type FieldPath,
  useFieldArray,
  useFormState,
  type UseFormReturn,
  useWatch,
} from "react-hook-form";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";

import { MarkdownEditor } from "../editor/MarkdownEditor";
import type { MediaUploads } from "../editor/use-media-uploads";
import {
  emptyOption,
  emptyPair,
  emptyStatement,
  LIMITS,
  listOf,
  type ListField,
  type QuestionValues,
} from "../schema";
import { optionLetter } from "./QuestionView";

type Props = { form: UseFormReturn<QuestionValues>; uploads: MediaUploads };

/** Bingkai daftar: judul, galat seluruh daftar (kunci kosong, isi kembar), dan tombol tambah. */
function List({
  form,
  name,
  legend,
  hint,
  add,
  children,
}: {
  form: Props["form"];
  name: ListField;
  legend: string;
  hint?: string;
  add?: ReactNode;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const { errors } = useFormState({ control: form.control, name });
  const error = errors[name]?.root?.message;
  return (
    <fieldset
      className="flex flex-col gap-3"
      aria-describedby={error ? `question-${name}-error` : undefined}
    >
      <legend className="mb-1 text-sm font-medium text-foreground">{legend}</legend>
      {hint ? <p className="text-xs text-muted-foreground">{hint}</p> : null}
      {error ? (
        <p id={`question-${name}-error`} role="alert" className="text-sm text-destructive">
          {t(`common.validation.${error}`, { defaultValue: t("common.validation.invalid") })}
        </p>
      ) : null}
      {children}
      {add}
    </fieldset>
  );
}

function RemoveRow({
  label,
  disabled,
  onClick,
}: {
  label: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <Button variant="ghost" size="sm" disabled={disabled} onClick={onClick}>
      {label}
    </Button>
  );
}

const TRUTHS = ["true", "false"] as const;
const RADIO_CLASS = "size-4 shrink-0 accent-primary";

/** Kunci opsi: satu untuk PG dan Benar/Salah, boleh lebih untuk PG Kompleks. */
function KeyInput({
  form,
  name,
  index,
  single,
}: {
  form: Props["form"];
  name: "options" | "truth";
  index: number;
  single: boolean;
}) {
  const { t } = useTranslation();
  const checked = useWatch({ control: form.control, name: `${name}.${index}.is_correct` });
  const mark = (at: number, value: boolean) =>
    form.setValue(`${name}.${at}.is_correct`, value, {
      shouldDirty: true,
      shouldValidate: form.formState.isSubmitted,
    });
  return (
    <label className="flex items-center gap-2 text-sm">
      <input
        type={single ? "radio" : "checkbox"}
        name={single ? `question-${name}-key` : undefined}
        className={RADIO_CLASS}
        checked={checked}
        onChange={(event) => {
          if (single) {
            form.getValues(name).forEach((option, at) => {
              if (option.is_correct && at !== index) mark(at, false);
            });
          }
          mark(index, event.target.checked);
        }}
      />
      {t("question_bank.question.mark_key", { letter: optionLetter(index) })}
    </label>
  );
}

function RichText({
  form,
  uploads,
  name,
  id,
  label,
}: Props & { name: FieldPath<QuestionValues>; id: string; label: string }) {
  return (
    <Controller
      control={form.control}
      name={name}
      render={({ field, fieldState }) => (
        <MarkdownEditor
          id={id}
          label={label}
          compact
          required
          error={fieldState.error?.message}
          value={field.value as string}
          onChange={field.onChange}
          inputRef={field.ref}
          uploads={uploads}
        />
      )}
    />
  );
}

function OptionFields({ form, uploads, single }: Props & { single: boolean }) {
  const { t } = useTranslation();
  const rows = useFieldArray({ control: form.control, name: "options", keyName: "key" });
  return (
    <List
      form={form}
      name="options"
      legend={t("question_bank.fields.options")}
      hint={t(single ? "question_bank.question.one_key" : "question_bank.question.many_keys")}
      add={
        <Button
          className="self-start"
          variant="outline"
          disabled={rows.fields.length >= LIMITS.options.max}
          onClick={() => rows.append(emptyOption(), { shouldFocus: false })}
        >
          {t("question_bank.question.add_option")}
        </Button>
      }
    >
      {rows.fields.map((row, index) => {
        const label = t("question_bank.question.option", { letter: optionLetter(index) });
        return (
          <div key={row.key} className="flex flex-col gap-2 rounded-lg border border-border p-3">
            <RichText
              form={form}
              uploads={uploads}
              name={`options.${index}.content`}
              id={`question-option-${index}`}
              label={label}
            />
            <div className="flex items-center justify-between gap-2">
              <KeyInput form={form} name="options" index={index} single={single} />
              <RemoveRow
                label={t("question_bank.question.remove", { name: label })}
                disabled={rows.fields.length <= LIMITS.options.min}
                onClick={() => rows.remove(index)}
              />
            </div>
          </div>
        );
      })}
    </List>
  );
}

function TruthFields({ form }: Pick<Props, "form">) {
  const { t } = useTranslation();
  const rows = useFieldArray({ control: form.control, name: "truth", keyName: "key" });
  return (
    <List
      form={form}
      name="truth"
      legend={t("question_bank.fields.options")}
      hint={t("question_bank.question.one_key")}
    >
      {rows.fields.map((row, index) => (
        <Controller
          key={row.key}
          control={form.control}
          name={`truth.${index}.content`}
          render={({ field, fieldState }) => (
            <div className="flex flex-col gap-2 rounded-lg border border-border p-3">
              <FormField
                id={`question-truth-${index}`}
                label={t("question_bank.question.option", { letter: optionLetter(index) })}
                error={fieldState.error?.message}
              >
                <Input
                  {...field}
                  id={`question-truth-${index}`}
                  aria-required
                  aria-invalid={fieldState.invalid}
                  aria-describedby={
                    fieldState.invalid ? `question-truth-${index}-error` : undefined
                  }
                />
              </FormField>
              <KeyInput form={form} name="truth" index={index} single />
            </div>
          )}
        />
      ))}
    </List>
  );
}

function StatementFields({ form, uploads }: Props) {
  const { t } = useTranslation();
  const rows = useFieldArray({ control: form.control, name: "statements", keyName: "key" });
  return (
    <List
      form={form}
      name="statements"
      legend={t("question_bank.fields.statements")}
      add={
        <Button
          className="self-start"
          variant="outline"
          disabled={rows.fields.length >= LIMITS.statements.max}
          onClick={() => rows.append(emptyStatement(), { shouldFocus: false })}
        >
          {t("question_bank.question.add_statement")}
        </Button>
      }
    >
      {rows.fields.map((row, index) => {
        const label = t("question_bank.question.statement", { number: index + 1 });
        return (
          <div key={row.key} className="flex flex-col gap-2 rounded-lg border border-border p-3">
            <RichText
              form={form}
              uploads={uploads}
              name={`statements.${index}.content`}
              id={`question-statement-${index}`}
              label={label}
            />
            <div className="flex flex-wrap items-start justify-between gap-2">
              <Controller
                control={form.control}
                name={`statements.${index}.is_true`}
                render={({ field, fieldState }) => (
                  <div className="flex flex-col gap-1">
                    <div
                      role="radiogroup"
                      aria-label={t("question_bank.question.statement_key", { number: index + 1 })}
                      className="flex gap-4"
                    >
                      {TRUTHS.map((truth, at) => (
                        <label key={truth} className="flex items-center gap-2 text-sm">
                          <input
                            type="radio"
                            ref={at === 0 ? field.ref : undefined}
                            name={`question-statement-key-${row.key}`}
                            className={RADIO_CLASS}
                            checked={field.value === truth}
                            onChange={() => field.onChange(truth)}
                          />
                          {t(`question_bank.truth.${truth}`)}
                        </label>
                      ))}
                    </div>
                    {fieldState.error ? (
                      <p role="alert" className="text-xs text-destructive">
                        {t("question_bank.question.choose_truth")}
                      </p>
                    ) : null}
                  </div>
                )}
              />
              <RemoveRow
                label={t("question_bank.question.remove", { name: label })}
                disabled={rows.fields.length <= LIMITS.statements.min}
                onClick={() => rows.remove(index)}
              />
            </div>
          </div>
        );
      })}
    </List>
  );
}

function PairFields({ form, uploads }: Props) {
  const { t } = useTranslation();
  const rows = useFieldArray({ control: form.control, name: "pairs", keyName: "key" });
  return (
    <List
      form={form}
      name="pairs"
      legend={t("question_bank.fields.pairs")}
      hint={t("question_bank.question.pairs_hint")}
      add={
        <Button
          className="self-start"
          variant="outline"
          disabled={rows.fields.length >= LIMITS.pairs.max}
          onClick={() => rows.append(emptyPair(), { shouldFocus: false })}
        >
          {t("question_bank.question.add_pair")}
        </Button>
      }
    >
      {rows.fields.map((row, index) => {
        const number = index + 1;
        return (
          <div key={row.key} className="flex flex-col gap-2 rounded-lg border border-border p-3">
            <div className="grid gap-3 lg:grid-cols-2">
              <RichText
                form={form}
                uploads={uploads}
                name={`pairs.${index}.left_content`}
                id={`question-pair-${index}-left`}
                label={t("question_bank.question.pair_left", { number })}
              />
              <RichText
                form={form}
                uploads={uploads}
                name={`pairs.${index}.right_content`}
                id={`question-pair-${index}-right`}
                label={t("question_bank.question.pair_right", { number })}
              />
            </div>
            <div className="flex justify-end">
              <RemoveRow
                label={t("question_bank.question.remove", {
                  name: t("question_bank.question.pair", { number }),
                })}
                disabled={rows.fields.length <= LIMITS.pairs.min}
                onClick={() => rows.remove(index)}
              />
            </div>
          </div>
        );
      })}
    </List>
  );
}

export function AnswerFields({ form, uploads }: Props) {
  const type = useWatch({ control: form.control, name: "type" });
  switch (listOf(type)) {
    case "options":
      return <OptionFields form={form} uploads={uploads} single={type === "multiple_choice"} />;
    case "truth":
      return <TruthFields form={form} />;
    case "statements":
      return <StatementFields form={form} uploads={uploads} />;
    case "pairs":
      return <PairFields form={form} uploads={uploads} />;
    case null:
      return null;
  }
}
