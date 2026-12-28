// Satu soal seperti yang dilihat guru: wacana, isi, opsi beserta kuncinya, dan pembahasan. Dipakai
// pratinjau editor dan soal yang hanya boleh dilihat (Q-154 opsi a).
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";
import type { MediaUrls } from "@/shared/lib/markdown/media";
import { Badge } from "@/shared/ui/badge";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";

import type { Passage } from "../api";
import { listOf, type QuestionValues } from "../schema";

export const optionLetter = (index: number) => String.fromCharCode(65 + index);

function Row({ correct, children }: { correct?: boolean; children: ReactNode }) {
  return (
    <li
      className={cn(
        "flex items-start gap-3 rounded-lg border p-3",
        correct ? "border-primary bg-primary/5 dark:bg-primary/15" : "border-border",
      )}
    >
      {children}
    </li>
  );
}

export function QuestionView({
  values,
  passage,
  media,
}: {
  values: QuestionValues;
  passage: Pick<Passage, "title" | "content" | "media"> | undefined;
  media: MediaUrls;
}) {
  const { t } = useTranslation();
  const list = listOf(values.type);
  const text = (content: string) => (
    <div className="min-w-0 flex-1">
      <MarkdownRenderer media={media}>{content}</MarkdownRenderer>
    </div>
  );

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap gap-2">
        <Badge variant="secondary">{t(`common.question_type.${values.type}`)}</Badge>
        <Badge variant="outline">
          {t("question_bank.question.weight_badge", { weight: values.weight || "–" })}
        </Badge>
      </div>
      {passage ? (
        <section
          aria-label={t("question_bank.fields.passage")}
          className="rounded-lg border border-border bg-muted/40 p-3"
        >
          <p className="mb-2 text-sm font-semibold text-foreground">{passage.title}</p>
          <MarkdownRenderer media={passage.media}>{passage.content}</MarkdownRenderer>
        </section>
      ) : null}
      <MarkdownRenderer media={media}>{values.content}</MarkdownRenderer>
      {list === "options" || list === "truth" ? (
        <ol className="flex flex-col gap-2">
          {values[list].map((option, index) => (
            <Row key={index} correct={option.is_correct}>
              <span className="leading-7 font-semibold">{optionLetter(index)}.</span>
              {text(option.content)}
              {option.is_correct ? <Badge>{t("question_bank.question.key")}</Badge> : null}
            </Row>
          ))}
        </ol>
      ) : null}
      {list === "statements" ? (
        <ol className="flex flex-col gap-2">
          {values.statements.map((statement, index) => (
            <Row key={index}>
              {text(statement.content)}
              {statement.is_true ? (
                <Badge variant="secondary">{t(`question_bank.truth.${statement.is_true}`)}</Badge>
              ) : null}
            </Row>
          ))}
        </ol>
      ) : null}
      {list === "pairs" ? (
        <ol className="flex flex-col gap-2">
          {values.pairs.map((pair, index) => (
            <Row key={index}>
              {text(pair.left_content)}
              <span aria-hidden="true">{"→"}</span>
              {text(pair.right_content)}
            </Row>
          ))}
        </ol>
      ) : null}
      {values.explanation.trim() ? (
        <section
          aria-label={t("question_bank.fields.explanation")}
          className="border-t border-border pt-3"
        >
          <p className="mb-1 text-sm font-semibold text-foreground">
            {t("question_bank.fields.explanation")}
          </p>
          <MarkdownRenderer media={media}>{values.explanation}</MarkdownRenderer>
        </section>
      ) : null}
    </div>
  );
}
