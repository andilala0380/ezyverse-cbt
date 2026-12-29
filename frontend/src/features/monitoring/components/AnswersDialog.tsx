// Dialog detail jawaban peserta (PRD PRC-02; ADR-0027): soal menurut urutan peserta itu, jawabannya,
// hasil per soal, dan kunci bila server mengirimnya.
import { Fragment, memo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";
import { Skeleton } from "@/shared/ui/skeleton";

import type { ParticipantAnswers } from "../api";
import { useAnswers } from "../queries";
import { ResultBadge, resultOf, ReviewedQuestion, type Result } from "./ReviewedQuestion";

const RESULTS: readonly Result[] = ["correct", "partial", "wrong", "ungraded", "empty"];

function Answers({ answers }: { answers: ParticipantAnswers }) {
  const { t } = useTranslation();
  const { questions, passages, media } = answers;
  if (questions.length === 0) {
    return <p className="py-6 text-center">{t("monitoring.answers.empty")}</p>;
  }
  return (
    <>
      <ul className="flex flex-wrap gap-2">
        {RESULTS.map((result) => {
          const total = questions.filter((question) => resultOf(question) === result).length;
          return total === 0 ? null : (
            <li key={result}>
              <ResultBadge result={result}>: {total}</ResultBadge>
            </li>
          );
        })}
      </ul>
      {questions.map((question, index) => {
        const passage = passages.find(({ id }) => id === question.passage_id);
        return (
          <Fragment key={question.id}>
            <hr className="border-border" />
            {passage ? (
              // Wacana yang sama untuk soal berurutan cukup terbuka di soal pertamanya.
              <details
                open={questions[index - 1]?.passage_id !== passage.id}
                className="rounded-lg border border-border bg-muted/40 p-3"
              >
                <summary className="cursor-pointer font-semibold">{passage.title}</summary>
                <MarkdownRenderer media={media} className="mt-2">
                  {passage.content}
                </MarkdownRenderer>
              </details>
            ) : null}
            <ReviewedQuestion question={question} media={media} />
          </Fragment>
        );
      })}
    </>
  );
}

/** `memo`: event peserta lain tidak menggambar ulang soal yang sedang dibaca. */
export default memo(function AnswersDialog({
  exam,
  participantId,
  name,
  place,
  onClosed,
}: {
  exam: string;
  participantId: string;
  name: string;
  place: string;
  /** Setelah dialog selesai menutup, agar fokus sempat kembali ke tombol pembukanya. */
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const answers = useAnswers(exam, participantId);
  return (
    <Dialog
      open={open}
      onOpenChange={setOpen}
      onOpenChangeComplete={(shown) => {
        if (!shown) onClosed();
      }}
    >
      <DialogContent className="sm:max-w-3xl">
        <DialogHeader className="pr-8">
          <DialogTitle>{t("monitoring.answers.title", { name })}</DialogTitle>
          <DialogDescription>
            {place} · {t("monitoring.answers.snapshot")}
          </DialogDescription>
        </DialogHeader>
        <Button
          variant="outline"
          size="sm"
          className="justify-self-start"
          disabled={answers.isFetching}
          onClick={() => void answers.refetch()}
        >
          {t("monitoring.answers.reload")}
        </Button>
        {answers.error ? (
          <p role="alert" className="text-destructive">
            {errorMessage(answers.error)}
          </p>
        ) : null}
        {answers.data ? (
          <Answers answers={answers.data} />
        ) : answers.error ? null : (
          <div role="status">
            <span className="sr-only">{t("common.status.loading")}</span>
            <Skeleton aria-hidden="true" className="h-40 w-full" />
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
});
