// Soal satu paket (PRD QB-05, QB-11, QB-12; Q-135, Q-154 opsi a): filter jenis dan *Tanpa Kunci*,
// badge, banner jumlah, wacana, dan import Excel. Filter disimpan di alamat halaman agar tetap ada
// sepulang dari editor.
import { lazy, Suspense, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate, useParams, useSearchParams } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { useCursorPager } from "@/shared/lib/cursor";
import type { MediaKind } from "@/shared/lib/markdown/media";
import { Badge } from "@/shared/ui/badge";
import { Button, buttonVariants } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";
import { OptionSelect } from "@/shared/ui/option-select";

import type { Question, QuestionPackage } from "../api";
import { AccessNotice } from "../components/AccessNotice";
import { PackageMenu } from "../components/PackageMenu";
import { PassagesDialog } from "../components/PassagesDialog";
import { withoutMedia } from "../editor/markdown-edits";
import { BANK_PATH, newQuestionPath, questionPath } from "../paths";
import {
  useDeleteQuestion,
  usePackage,
  usePackageAccess,
  usePassages,
  useQuestions,
} from "../queries";
import { isQuestionType, QUESTION_TYPES } from "../schema";

const ImportQuestionsDialog = lazy(() => import("../components/ImportQuestionsDialog"));

const ALL = "all";
const MISSING = "missing";
const NO_PASSAGES: { id: string; title: string }[] = [];

function useColumns({
  packageId,
  search,
  passages,
  canEdit,
  canRemove,
  onDelete,
}: {
  packageId: string;
  search: string;
  passages: readonly { id: string; title: string }[];
  canEdit: boolean;
  canRemove: boolean;
  onDelete: (question: Question) => void;
}) {
  const { t } = useTranslation();
  return useMemo(() => {
    const passageTitle = new Map(passages.map((item) => [item.id, item.title]));
    const mediaLabel = (kind: MediaKind) => t(`common.media.${kind}`);
    const col = dataColumns<Question>();
    return col.columns([
      col.accessor("number", { header: () => t("question_bank.fields.number") }),
      col.accessor("content", {
        header: () => t("question_bank.fields.content"),
        cell: ({ row: { original: question } }) => {
          const passage = question.passage_id ? passageTitle.get(question.passage_id) : undefined;
          return (
            <div className="flex min-w-64 flex-col gap-1 whitespace-normal">
              <div className="line-clamp-3">
                <MarkdownRenderer>{withoutMedia(question.content, mediaLabel)}</MarkdownRenderer>
              </div>
              {passage ? (
                <span className="text-xs text-muted-foreground">
                  {t("question_bank.question.passage", { name: passage })}
                </span>
              ) : null}
            </div>
          );
        },
      }),
      col.accessor("type", {
        header: () => t("question_bank.fields.type"),
        cell: ({ row }) => (
          <span className="flex flex-col items-start gap-1">
            {t(`common.question_type.${row.original.type}`, { defaultValue: row.original.type })}
            {row.original.missing_key ? (
              <Badge variant="destructive">{t("question_bank.question.missing_key")}</Badge>
            ) : null}
          </span>
        ),
      }),
      col.accessor("weight", { header: () => t("question_bank.fields.weight") }),
      col.display({
        id: "actions",
        header: () => <span className="sr-only">{t("question_bank.actions.column")}</span>,
        cell: ({ row: { original: question } }) => {
          const name = t("question_bank.question.name", { number: question.number });
          const open = t(canEdit ? "question_bank.actions.edit" : "question_bank.actions.view");
          const openLabel = `${open} ${name}`;
          const deleteLabel = `${t("question_bank.actions.delete")} ${name}`;
          return (
            <span className="flex justify-end gap-1">
              <Link
                to={questionPath(packageId, question.id) + search}
                aria-label={openLabel}
                className={buttonVariants({ variant: "outline", size: "sm" })}
              >
                {open}
              </Link>
              {canRemove ? (
                <Button
                  variant="destructive"
                  size="sm"
                  aria-label={deleteLabel}
                  onClick={() => onDelete(question)}
                >
                  {t("question_bank.actions.delete")}
                </Button>
              ) : null}
            </span>
          );
        },
      }),
    ]);
  }, [packageId, search, passages, canEdit, canRemove, onDelete, t]);
}

function PackageView({ pkg, timeZone }: { pkg: QuestionPackage; timeZone?: string }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const access = usePackageAccess()(pkg);
  const [params, setParams] = useSearchParams();
  const type = params.get("type");
  const filterType = isQuestionType(type) ? type : undefined;
  const missingKey = params.get("key") === MISSING;
  const search = params.size ? `?${params.toString()}` : "";
  const pager = useCursorPager();
  const questions = useQuestions(pkg.id, {
    type: filterType,
    missingKey,
    pageSize: pager.pageSize,
    cursor: pager.cursor,
  });
  const passages = usePassages(pkg.id);
  const remove = useDeleteQuestion(pkg.id);
  const [deleting, setDeleting] = useState<Question | null>(null);
  const [passagesOpen, setPassagesOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const columns = useColumns({
    packageId: pkg.id,
    search,
    passages: passages.data ?? NO_PASSAGES,
    canEdit: access.edit,
    canRemove: access.removeQuestions,
    onDelete: setDeleting,
  });
  const summary = questions.data?.summary;

  const setFilter = (name: "type" | "key", value: string) => {
    pager.reset();
    setParams(
      (current) => {
        if (value === ALL) current.delete(name);
        else current.set(name, value);
        return current;
      },
      { replace: true },
    );
  };
  const filterByType = (value: string) => setFilter("type", value);
  const filterByKey = (value: string) => setFilter("key", value);
  const closeDelete = () => {
    remove.reset();
    setDeleting(null);
  };

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <Link to={BANK_PATH} className="text-sm text-muted-foreground hover:text-foreground">
            {t("question_bank.package.back")}
          </Link>
          <h1 className="text-title-lg font-semibold break-words text-foreground">{pkg.name}</h1>
          <p className="text-sm text-muted-foreground">
            <span className="font-mono">{pkg.code}</span>
            {" · "}
            {pkg.owner_name ?? pkg.owner_username}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="outline" onClick={() => setPassagesOpen(true)}>
            {t("question_bank.passages.open", { total: passages.data?.length ?? 0 })}
          </Button>
          {access.edit ? (
            <>
              <Button variant="outline" onClick={() => setImportOpen(true)}>
                {t("question_bank.import.open")}
              </Button>
              <Button onClick={() => void navigate(newQuestionPath(pkg.id) + search)}>
                {t("question_bank.question.create")}
              </Button>
            </>
          ) : null}
          <PackageMenu pkg={pkg} timeZone={timeZone} onDeleted={() => void navigate(BANK_PATH)} />
        </div>
      </div>

      <AccessNotice pkg={pkg} access={access} />

      <div className="flex flex-wrap gap-3">
        <OptionSelect
          label={t("question_bank.filter.type")}
          className="w-64"
          value={filterType ?? ALL}
          onChange={filterByType}
          options={[
            {
              value: ALL,
              label: t("question_bank.filter.all_types", { total: summary?.total ?? 0 }),
            },
            ...QUESTION_TYPES.map((item) => ({
              value: item,
              label: t("question_bank.filter.with_total", {
                name: t(`common.question_type.${item}`),
                total: summary?.by_type[item] ?? 0,
              }),
            })),
          ]}
        />
        <OptionSelect
          label={t("question_bank.filter.key")}
          className="w-64"
          value={missingKey ? MISSING : ALL}
          onChange={filterByKey}
          options={[
            { value: ALL, label: t("question_bank.filter.all_keys") },
            {
              value: MISSING,
              label: t("question_bank.filter.with_total", {
                name: t("question_bank.filter.missing"),
                total: summary?.missing_key ?? 0,
              }),
            },
          ]}
        />
      </div>

      {summary?.missing_key ? (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-sm text-foreground">
          <p role="status">
            {t("question_bank.question.missing_banner", { total: summary.missing_key })}
          </p>
          {missingKey ? null : (
            <Button variant="outline" size="sm" onClick={() => filterByKey(MISSING)}>
              {t("question_bank.question.show_missing")}
            </Button>
          )}
        </div>
      ) : null}

      <DataTable
        caption={t("question_bank.question.table", { name: pkg.name })}
        columns={columns}
        data={questions.data?.items ?? []}
        getRowId={(question) => question.id}
        loading={questions.isPending}
        error={questions.error ? errorMessage(questions.error) : null}
        onRetry={() => void questions.refetch()}
        emptyText={t(
          filterType || missingKey
            ? "question_bank.question.empty_filter"
            : "question_bank.question.empty",
        )}
        pagination={{ pager, nextCursor: questions.data?.next_cursor ?? null }}
      />

      {passagesOpen ? (
        <PassagesDialog
          packageId={pkg.id}
          canEdit={access.edit}
          canRemove={access.removeQuestions}
          onClose={() => setPassagesOpen(false)}
        />
      ) : null}
      {importOpen ? (
        <Suspense fallback={null}>
          <ImportQuestionsDialog packageId={pkg.id} onClose={() => setImportOpen(false)} />
        </Suspense>
      ) : null}
      {deleting ? (
        <ConfirmDialog
          open
          destructive
          title={t("question_bank.question.delete_title", { number: deleting.number })}
          description={t("question_bank.question.delete_description")}
          confirmLabel={t("question_bank.actions.delete")}
          pending={remove.isPending}
          error={remove.error ? errorMessage(remove.error) : null}
          onConfirm={() => remove.mutate(deleting.id, { onSuccess: closeDelete })}
          onCancel={closeDelete}
        />
      ) : null}
    </section>
  );
}

export default function PackagePage({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const pkg = usePackage(id);
  if (pkg.data) return <PackageView key={id} pkg={pkg.data} timeZone={timeZone} />;
  if (pkg.isPending) {
    return (
      <p role="status" className="text-sm text-muted-foreground">
        {t("common.status.loading")}
      </p>
    );
  }
  return (
    <div role="alert" className="flex flex-col items-start gap-2 text-sm text-destructive">
      {errorMessage(pkg.error)}
      <Button variant="outline" onClick={() => void pkg.refetch()}>
        {t("common.actions.retry")}
      </Button>
    </div>
  );
}
