// Panel nomor soal (PRD STU-03; Q-149 a): dijawab, ragu-ragu, atau belum dijawab. Status juga ada di
// nama tombol dan tanda "?", sehingga tidak bergantung pada warna.
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";

import type { PaperQuestion } from "../api";

import type { Answer } from "./answer-saver";
import { isAnswered } from "./value";

const STATUS = ["answered", "doubtful", "empty"] as const;
type Status = (typeof STATUS)[number];

const STATUS_CLASS: Record<Status, string> = {
  answered: "border-primary bg-primary text-primary-foreground",
  doubtful: "border-warning bg-warning text-gray-950",
  empty: "border-border bg-background text-foreground hover:bg-muted",
};

export function statusOf(answer: Answer | undefined): Status {
  if (answer?.doubtful) return "doubtful";
  return answer && isAnswered(answer.value) ? "answered" : "empty";
}

export function NumberPanel({
  questions,
  answers,
  current,
  onPick,
}: {
  questions: PaperQuestion[];
  answers: ReadonlyMap<string, Answer>;
  current: number;
  onPick: (index: number) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col gap-4">
      <ol className="grid grid-cols-5 gap-2">
        {questions.map((question, index) => {
          const status = statusOf(answers.get(question.id));
          return (
            <li key={question.id}>
              <button
                type="button"
                aria-current={index === current ? "step" : undefined}
                aria-label={t("student_exams.work.panel_item", {
                  number: question.number,
                  status: t(`student_exams.work.status.${status}`),
                })}
                onClick={() => onPick(index)}
                className={cn(
                  "relative h-10 w-full rounded-lg border text-sm font-semibold tabular-nums not-aria-[current]:outline-none focus-visible:ring-3 focus-visible:ring-ring/50 aria-[current]:outline-2 aria-[current]:outline-offset-2 aria-[current]:outline-foreground",
                  STATUS_CLASS[status],
                )}
              >
                {question.number}
                {status === "doubtful" ? (
                  <span aria-hidden="true" className="absolute top-0 right-1 text-xs">
                    ?
                  </span>
                ) : null}
              </button>
            </li>
          );
        })}
      </ol>
      <ul className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
        {STATUS.map((status) => (
          <li key={status} className="flex items-center gap-1.5">
            <span
              aria-hidden="true"
              className={cn("size-3 rounded-sm border", STATUS_CLASS[status])}
            />
            {t(`student_exams.work.status.${status}`)}
          </li>
        ))}
      </ul>
    </div>
  );
}
