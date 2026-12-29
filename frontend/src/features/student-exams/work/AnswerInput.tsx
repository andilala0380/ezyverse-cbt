// Isian jawaban per tipe soal (PRD STU-03, STU-05; Q-145). Satu perubahan = satu panggilan `onChange`;
// penundaan kiriman uraian diatur pemanggil.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { type AnswerValue, choicesOf, entriesOf, letter, textOf } from "@/shared/lib/answer-value";
import { cn } from "@/shared/lib/cn";
import type { MediaUrls } from "@/shared/lib/markdown/media";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";
import { Textarea } from "@/shared/ui/textarea";

import type { PaperQuestion } from "../api";

import { ESSAY_MAX, setEntry, toggleChoice } from "./value";

type InputProps = {
  question: PaperQuestion;
  value: AnswerValue;
  media: MediaUrls;
  /** ID judul soal, dipakai sebagai nama grup isian. */
  labelledBy: string;
  onChange: (value: AnswerValue) => void;
};

/** Baris opsi: kotak pilih asli, huruf, lalu isi Markdown. Seluruh baris dapat diklik. */
function OptionRow({
  index,
  checked,
  children,
  input,
}: {
  index: number;
  checked: boolean;
  children: ReactNode;
  input: ReactNode;
}) {
  return (
    <label
      className={cn(
        "flex cursor-pointer items-start gap-3 rounded-lg border p-3 transition-colors has-focus-visible:ring-3 has-focus-visible:ring-ring/50",
        checked ? "border-primary bg-primary/5 dark:bg-primary/15" : "border-border hover:bg-muted",
      )}
    >
      {input}
      <span className="min-w-5 leading-7 font-semibold">{letter(index)}.</span>
      <span className="min-w-0 flex-1">{children}</span>
    </label>
  );
}

const INPUT_CLASS = "mt-1.5 size-4 shrink-0 accent-primary outline-none";

function Options({
  question,
  value,
  media,
  labelledBy,
  onChange,
  multiple,
}: InputProps & { multiple: boolean }) {
  const chosen = multiple ? choicesOf(value) : [textOf(value)];
  return (
    <div
      role={multiple ? "group" : "radiogroup"}
      aria-labelledby={labelledBy}
      className="flex flex-col gap-2"
    >
      {question.options.map((option, index) => {
        const checked = chosen.includes(option.id);
        return (
          <OptionRow
            key={option.id}
            index={index}
            checked={checked}
            input={
              <input
                type={multiple ? "checkbox" : "radio"}
                name={question.id}
                checked={checked}
                onChange={() => onChange(multiple ? toggleChoice(value, option.id) : option.id)}
                className={INPUT_CLASS}
              />
            }
          >
            <MarkdownRenderer media={media}>{option.content}</MarkdownRenderer>
          </OptionRow>
        );
      })}
    </div>
  );
}

function Statements({ question, value, media, onChange }: InputProps) {
  const { t } = useTranslation();
  const chosen = entriesOf<boolean>(value);
  return (
    <ol className="flex flex-col gap-2">
      {question.statements.map((statement) => {
        const label = `statement-${statement.id}`;
        return (
          <li
            key={statement.id}
            className="flex flex-col gap-3 rounded-lg border border-border p-3 sm:flex-row sm:items-start sm:justify-between"
          >
            <div id={label} className="min-w-0 flex-1">
              <MarkdownRenderer media={media}>{statement.content}</MarkdownRenderer>
            </div>
            <div role="radiogroup" aria-labelledby={label} className="flex shrink-0 gap-2">
              {([true, false] as const).map((truth) => (
                <label
                  key={String(truth)}
                  className={cn(
                    "flex cursor-pointer items-center gap-2 rounded-lg border px-3 py-2 text-sm has-focus-visible:ring-3 has-focus-visible:ring-ring/50",
                    chosen[statement.id] === truth
                      ? "border-primary bg-primary/5 dark:bg-primary/15"
                      : "border-border hover:bg-muted",
                  )}
                >
                  <input
                    type="radio"
                    name={statement.id}
                    checked={chosen[statement.id] === truth}
                    onChange={() => onChange(setEntry(value, statement.id, truth))}
                    className="size-4 accent-primary outline-none"
                  />
                  {t(truth ? "student_exams.work.true" : "student_exams.work.false")}
                </label>
              ))}
            </div>
          </li>
        );
      })}
    </ol>
  );
}

/** Teks opsi `<select>`: isi polos ikut ditulis; isi berformat cukup hurufnya, terbaca di daftar. */
function rightLabel(index: number, content: string): string {
  const plain = !/[*_`$[\]!<>#|\\\n]/.test(content) && content.length <= 80;
  return plain ? `${letter(index)}. ${content}` : letter(index);
}

function Matching({ question, value, media, onChange }: InputProps) {
  const { t } = useTranslation();
  const chosen = entriesOf<number>(value);
  const { left = [], right = [] } = question.matching ?? {};
  return (
    <div className="flex flex-col gap-4">
      <section aria-labelledby={`right-${question.id}`} className="rounded-lg bg-muted/50 p-3">
        <h3 id={`right-${question.id}`} className="mb-2 text-sm font-semibold">
          {t("student_exams.work.matching_choices")}
        </h3>
        <ul className="grid gap-2 sm:grid-cols-2">
          {right.map((item, position) => (
            <li key={item.index} className="flex gap-2">
              <span className="leading-7 font-semibold">{letter(position)}.</span>
              <div className="min-w-0 flex-1">
                <MarkdownRenderer media={media}>{item.content}</MarkdownRenderer>
              </div>
            </li>
          ))}
        </ul>
      </section>
      <ol className="flex flex-col gap-2">
        {left.map((item) => {
          const label = `left-${item.id}`;
          return (
            <li
              key={item.id}
              className="flex flex-col gap-3 rounded-lg border border-border p-3 sm:flex-row sm:items-center sm:justify-between"
            >
              <div id={label} className="min-w-0 flex-1">
                <MarkdownRenderer media={media}>{item.content}</MarkdownRenderer>
              </div>
              <select
                aria-labelledby={label}
                value={chosen[item.id] ?? ""}
                onChange={(event) =>
                  onChange(
                    setEntry(
                      value,
                      item.id,
                      event.target.value === "" ? undefined : Number(event.target.value),
                    ),
                  )
                }
                className="h-10 w-full rounded-lg border border-input bg-background px-2 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 sm:w-64"
              >
                <option value="">{t("student_exams.work.matching_empty")}</option>
                {right.map((choice, position) => (
                  <option key={choice.index} value={choice.index}>
                    {rightLabel(position, choice.content)}
                  </option>
                ))}
              </select>
            </li>
          );
        })}
      </ol>
    </div>
  );
}

function Essay({ value, labelledBy, onChange }: InputProps) {
  const { t } = useTranslation();
  return (
    <Textarea
      aria-labelledby={labelledBy}
      value={textOf(value)}
      onChange={(event) => onChange(event.target.value === "" ? null : event.target.value)}
      maxLength={ESSAY_MAX}
      placeholder={t("student_exams.work.essay_placeholder")}
      className="min-h-48"
    />
  );
}

export function AnswerInput(props: InputProps) {
  switch (props.question.type) {
    case "complex_multiple_choice":
      return <Options {...props} multiple />;
    case "multiple_true_false":
      return <Statements {...props} />;
    case "matching":
      return <Matching {...props} />;
    case "essay":
      return <Essay {...props} />;
    default:
      return <Options {...props} multiple={false} />;
  }
}
