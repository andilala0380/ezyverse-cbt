// Halaman satu soal (Q-154 opsi a): editor bila paket boleh diubah, selain itu hanya dilihat.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, Navigate, useLocation, useParams } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { Button } from "@/shared/ui/button";

import type { Passage, Question, QuestionPackage } from "../api";
import { AccessNotice } from "../components/AccessNotice";
import { QuestionForm } from "../components/QuestionForm";
import { QuestionView } from "../components/QuestionView";
import { packagePath } from "../paths";
import { usePackage, usePackageAccess, usePassages, useQuestion } from "../queries";
import { valuesOf } from "../schema";

function Loaded({
  pkg,
  question,
  passages,
}: {
  pkg: QuestionPackage;
  question: Question | null;
  passages: readonly Passage[];
}) {
  const { t } = useTranslation();
  const { search } = useLocation();
  const access = usePackageAccess()(pkg);
  // Keputusan saat dibuka dipertahankan: paket yang terkunci sewaktu guru mengetik tidak membuang
  // ketikannya; simpan akan ditolak server dengan alasannya.
  const [editable] = useState(access.edit);
  const backTo = packagePath(pkg.id) + search;

  if (editable) {
    return (
      <QuestionForm
        pkg={pkg}
        question={question}
        passages={passages}
        canRemovePassages={access.removeQuestions}
        backTo={backTo}
      />
    );
  }
  if (!question) return <Navigate to={backTo} replace />;
  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-col gap-1">
        <Link to={backTo} className="text-sm text-muted-foreground hover:text-foreground">
          {t("question_bank.question.back", { name: pkg.name })}
        </Link>
        <h1 className="text-title-lg font-semibold text-foreground">
          {t("question_bank.question.view_title", { number: question.number })}
        </h1>
      </div>
      <AccessNotice pkg={pkg} access={access} />
      <div className="max-w-3xl rounded-xl border border-border bg-card p-4">
        <QuestionView
          values={valuesOf(question, [
            t("question_bank.truth.true"),
            t("question_bank.truth.false"),
          ])}
          passage={passages.find((item) => item.id === question.passage_id)}
          media={question.media}
        />
      </div>
    </section>
  );
}

function ExistingQuestion({
  pkg,
  questionId,
  passages,
}: {
  pkg: QuestionPackage;
  questionId: string;
  passages: readonly Passage[];
}) {
  const question = useQuestion(pkg.id, questionId);
  if (question.data) return <Loaded pkg={pkg} question={question.data} passages={passages} />;
  return <Pending error={question.error} onRetry={() => void question.refetch()} />;
}

function Pending({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const { t } = useTranslation();
  if (!error) {
    return (
      <p role="status" className="text-sm text-muted-foreground">
        {t("common.status.loading")}
      </p>
    );
  }
  return (
    <div role="alert" className="flex flex-col items-start gap-2 text-sm text-destructive">
      {errorMessage(error)}
      <Button variant="outline" onClick={onRetry}>
        {t("common.actions.retry")}
      </Button>
    </div>
  );
}

export default function QuestionPage() {
  const { id = "", questionId } = useParams();
  const pkg = usePackage(id);
  const passages = usePassages(id);
  if (!pkg.data || !passages.data) {
    return (
      <Pending
        error={pkg.error ?? passages.error}
        onRetry={() => {
          void pkg.refetch();
          void passages.refetch();
        }}
      />
    );
  }
  return questionId ? (
    <ExistingQuestion
      key={questionId}
      pkg={pkg.data}
      questionId={questionId}
      passages={passages.data}
    />
  ) : (
    <Loaded pkg={pkg.data} question={null} passages={passages.data} />
  );
}
