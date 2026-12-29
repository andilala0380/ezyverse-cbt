// Satu soal milik peserta beserta jawaban dan hasilnya (PRD PRC-02; ADR-0027). Kunci hanya ditandai
// bila server mengirimnya. Jawaban dan kunci selalu disebut dengan teks, tidak hanya warna.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { choicesOf, entriesOf, letter, textOf } from "@/shared/lib/answer-value";
import { cn } from "@/shared/lib/cn";
import type { MediaUrls } from "@/shared/lib/markdown/media";
import { Badge } from "@/shared/ui/badge";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";

import type { ReviewedQuestion as Question } from "../api";

const RESULT_VARIANTS = {
  correct: "default",
  partial: "secondary",
  wrong: "destructive",
  ungraded: "outline",
  empty: "outline",
} as const;
export type Result = keyof typeof RESULT_VARIANTS;

export const resultOf = (question: Question) => (question.result ?? "empty") as Result;

export function ResultBadge({ result, children }: { result: Result; children?: ReactNode }) {
  const { t } = useTranslation();
  return (
    <Badge variant={RESULT_VARIANTS[result]}>
      {t(`monitoring.answers.result.${result}`)}
      {children}
    </Badge>
  );
}

type PartProps = { question: Question; media: MediaUrls };

function Row({ chosen = false, children }: { chosen?: boolean; children: ReactNode }) {
  return (
    <li
      className={cn(
        "flex flex-wrap items-start gap-x-3 gap-y-2 rounded-lg border p-3",
        chosen ? "border-primary bg-primary/5 dark:bg-primary/15" : "border-border",
      )}
    >
      {children}
    </li>
  );
}

/** Isi soal di samping tandanya; di layar sempit tandanya turun ke baris berikutnya. */
function Content({ media, children }: { media: MediaUrls; children: string }) {
  return (
    <div className="min-w-0 flex-1 basis-40">
      <MarkdownRenderer media={media}>{children}</MarkdownRenderer>
    </div>
  );
}

/** *Jawaban siswa: B* dan *Kunci: A* untuk satu pernyataan atau pasangan. */
function Marks({ answer, answerKey }: { answer: string | undefined; answerKey?: string }) {
  const { t } = useTranslation();
  return (
    <dl className="flex flex-col gap-0.5 text-sm">
      <div className="flex gap-1.5">
        <dt className="text-muted-foreground">{t("monitoring.answers.student")}:</dt>
        <dd className="font-semibold">{answer ?? "–"}</dd>
      </div>
      {answerKey === undefined ? null : (
        <div className="flex gap-1.5">
          <dt className="text-muted-foreground">{t("monitoring.answers.key")}:</dt>
          <dd className="font-semibold">{answerKey}</dd>
        </div>
      )}
    </dl>
  );
}

function Options({ question, media }: PartProps) {
  const { t } = useTranslation();
  const { answer } = question;
  const chosen = typeof answer === "string" ? [answer] : choicesOf(answer);
  const keys = choicesOf(question.key);
  return (
    <ol className="flex flex-col gap-2">
      {question.options.map((option, index) => (
        <Row key={option.id} chosen={chosen.includes(option.id)}>
          <span className="leading-7 font-semibold">{letter(index)}.</span>
          <Content media={media}>{option.content}</Content>
          {chosen.includes(option.id) ? <Badge>{t("monitoring.answers.student")}</Badge> : null}
          {keys.includes(option.id) ? (
            <Badge variant="outline">{t("monitoring.answers.key")}</Badge>
          ) : null}
        </Row>
      ))}
    </ol>
  );
}

function Statements({ question, media }: PartProps) {
  const { t } = useTranslation();
  const answers = entriesOf<boolean>(question.answer);
  const keys = entriesOf<boolean>(question.key);
  const text = (truth: boolean | undefined) =>
    truth === undefined
      ? undefined
      : t(truth ? "monitoring.answers.true" : "monitoring.answers.false");
  return (
    <ol className="flex flex-col gap-2">
      {question.statements.map(({ id, content }) => (
        <Row key={id}>
          <Content media={media}>{content}</Content>
          <Marks answer={text(answers[id])} answerKey={text(keys[id])} />
        </Row>
      ))}
    </ol>
  );
}

function Matching({ question, media }: PartProps) {
  const answers = entriesOf<number>(question.answer);
  const keys = entriesOf<number>(question.key);
  const { left = [], right = [] } = question.matching ?? {};
  const text = (index: number | undefined) => {
    const position = right.findIndex((item) => item.index === index);
    return position < 0 ? undefined : letter(position);
  };
  return (
    <div className="flex flex-col gap-2">
      <ol className="grid gap-2 rounded-lg bg-muted/50 p-3 sm:grid-cols-2">
        {right.map((item, position) => (
          <li key={item.index} className="flex gap-2">
            <span className="leading-7 font-semibold">{letter(position)}.</span>
            <Content media={media}>{item.content}</Content>
          </li>
        ))}
      </ol>
      <ol className="flex flex-col gap-2">
        {left.map(({ id, content }) => (
          <Row key={id}>
            <Content media={media}>{content}</Content>
            <Marks answer={text(answers[id])} answerKey={text(keys[id])} />
          </Row>
        ))}
      </ol>
    </div>
  );
}

/** Uraian tampil apa adanya, seperti yang diketik siswa. */
function Essay({ question }: PartProps) {
  const { t } = useTranslation();
  const text = textOf(question.answer);
  if (text === "") return null;
  return (
    <div className="rounded-lg border border-primary bg-primary/5 p-3 dark:bg-primary/15">
      <p className="mb-1 text-sm text-muted-foreground">{t("monitoring.answers.student")}</p>
      <p className="break-words whitespace-pre-wrap">{text}</p>
    </div>
  );
}

const PARTS: Record<string, (props: PartProps) => ReactNode> = {
  multiple_true_false: Statements,
  matching: Matching,
  essay: Essay,
};

export function ReviewedQuestion({ question, media }: PartProps) {
  const { t, i18n } = useTranslation();
  const Part = PARTS[question.type] ?? Options;
  const number = new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2 });
  const heading = `answer-${question.id}`;
  return (
    <article aria-labelledby={heading} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <h3 id={heading} className="font-semibold text-foreground">
          {t("monitoring.answers.number", { number: question.number })}
        </h3>
        <ResultBadge result={resultOf(question)} />
        {question.doubtful ? (
          <Badge variant="outline">{t("monitoring.answers.doubtful")}</Badge>
        ) : null}
        <span className="text-xs text-muted-foreground">
          {t(`common.question_type.${question.type}`)}
          {typeof question.points === "number"
            ? ` · ${t("monitoring.answers.points", {
                points: number.format(question.points),
                weight: number.format(question.weight),
              })}`
            : null}
        </span>
      </div>
      <MarkdownRenderer media={media}>{question.content}</MarkdownRenderer>
      <Part question={question} media={media} />
    </article>
  );
}
