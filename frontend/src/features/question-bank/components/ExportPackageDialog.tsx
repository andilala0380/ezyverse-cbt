// Export paket ke Word (PRD QB-10; Q-156 opsi a). Berkas disusun di browser dari data yang memang
// dapat dilihat pengguna, lalu langsung terunduh; menutup dialog membatalkannya.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { collectAll, MAX_LIMIT } from "@/shared/lib/cursor";
import { formatDateTime } from "@/shared/lib/datetime";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { toast } from "@/shared/ui/toast";

import {
  listExamTypes,
  listPassages,
  listQuestions,
  listSubjects,
  type QuestionPackage,
} from "../api";
import { downloadBlob } from "@/shared/lib/download";
import { questionPath } from "../paths";

type State =
  | { step: "questions" }
  | { step: "images"; done: number; total: number }
  | { step: "empty" }
  | { step: "partial"; numbers: number[] }
  | { step: "failed"; error: unknown };

const LOADING: State = { step: "questions" };

async function createExport(
  pkg: QuestionPackage,
  timeZone: string | undefined,
  signal: AbortSignal,
  onProgress: (done: number, total: number) => void,
) {
  // Nama mapel dan jenis ujian hanya keterangan di judul; export tetap jalan tanpanya.
  const [questions, passages, subjects, examTypes, { exportQuestions }] = await Promise.all([
    collectAll((cursor) => listQuestions(pkg.id, { cursor, limit: MAX_LIMIT })),
    collectAll((cursor) => listPassages(pkg.id, { cursor, limit: MAX_LIMIT })),
    listSubjects().catch(() => []),
    listExamTypes().catch(() => []),
    import("../docx-export"),
  ]);
  if (!questions.length) return null;
  return exportQuestions(
    {
      info: {
        code: pkg.code,
        name: pkg.name,
        subject: subjects.find(({ id }) => id === pkg.subject_id)?.name,
        examType: examTypes.find(({ id }) => id === pkg.exam_type_id)?.name,
        grade: pkg.grade_level,
      },
      questions,
      passages,
      linkOf: ({ id }) => window.location.origin + questionPath(pkg.id, id),
      exportedAt: formatDateTime(new Date().toISOString(), timeZone, "id"),
    },
    { signal, onProgress },
  );
}

export function ExportPackageDialog({
  pkg,
  timeZone,
  onClose,
}: {
  pkg: QuestionPackage;
  timeZone?: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [state, setState] = useState<State>(LOADING);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    const show = (next: State) => {
      if (!signal.aborted) setState(next);
    };
    const run = async () => {
      try {
        const file = await createExport(pkg, timeZone, signal, (done, total) =>
          show({ step: "images", done, total }),
        );
        if (signal.aborted) return;
        if (!file) return show({ step: "empty" });
        downloadBlob(file.name, file.blob);
        if (file.missing.length) return show({ step: "partial", numbers: file.missing });
        toast.add({
          title: t("question_bank.export.done", { name: file.name }),
          type: "success",
        });
        onClose();
      } catch (error) {
        show({ step: "failed", error });
      }
    };
    void run();
    return () => controller.abort();
    // Satu export per pembukaan dialog atau *Coba lagi*, bukan setiap kali paket dimuat ulang.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [attempt]);

  const retry = () => {
    setState(LOADING);
    setAttempt((current) => current + 1);
  };
  const working = state.step === "questions" || state.step === "images";

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("question_bank.export.title")}</DialogTitle>
          <DialogDescription>
            {t("question_bank.export.description", { name: pkg.name })}
          </DialogDescription>
        </DialogHeader>
        {state.step === "failed" ? (
          <p role="alert" className="text-sm text-destructive">
            {errorMessage(state.error)}
          </p>
        ) : (
          <p role="status" className="text-sm text-foreground">
            {state.step === "questions" ? t("question_bank.export.questions") : null}
            {state.step === "images"
              ? state.done < state.total
                ? t("question_bank.export.images", { done: state.done, total: state.total })
                : t("question_bank.export.writing")
              : null}
            {state.step === "empty" ? t("question_bank.export.empty") : null}
            {state.step === "partial"
              ? t("question_bank.export.partial", { numbers: state.numbers.join(", ") })
              : null}
          </p>
        )}
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {t(working ? "common.actions.cancel" : "common.actions.close")}
          </Button>
          {state.step === "failed" || state.step === "partial" ? (
            <Button onClick={retry}>{t("common.actions.retry")}</Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
