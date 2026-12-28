// Daftar paket soal (PRD QB-01, QB-02; Q-154 opsi a). Paket yang terlihat ditentukan server.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { useCursorPager } from "@/shared/lib/cursor";
import { useDebounced } from "@/shared/lib/use-debounced";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { Input } from "@/shared/ui/input";

import type { CodedItem, QuestionPackage } from "../api";
import { PackageMenu } from "../components/PackageMenu";
import { CreatePackageDialog } from "../components/PackageDialogs";
import { packagePath } from "../paths";
import { usePackageOptions, usePackages } from "../queries";

const NO_ITEMS: CodedItem[] = [];

function useColumns(
  subjects: readonly CodedItem[],
  examTypes: readonly CodedItem[],
  timeZone: string | undefined,
) {
  const { t } = useTranslation();
  return useMemo(() => {
    const subjectName = new Map(subjects.map((item) => [item.id, item.name]));
    const typeName = new Map(examTypes.map((item) => [item.id, item.name]));
    const col = dataColumns<QuestionPackage>();
    return col.columns([
      col.accessor("code", {
        header: () => t("question_bank.fields.code"),
        cell: ({ getValue }) => <span className="font-mono">{getValue()}</span>,
      }),
      col.accessor("name", {
        header: () => t("question_bank.fields.name"),
        cell: ({ row }) => (
          <span className="flex items-center gap-2">
            <Link
              to={packagePath(row.original.id)}
              className="font-medium text-foreground underline-offset-4 hover:underline"
            >
              {row.original.name}
            </Link>
            {row.original.locked ? (
              <Badge variant="secondary">{t("question_bank.package.locked")}</Badge>
            ) : null}
          </span>
        ),
      }),
      col.accessor("subject_id", {
        header: () => t("question_bank.fields.subject_id"),
        cell: ({ getValue }) => subjectName.get(getValue()) ?? "–",
      }),
      col.accessor("grade_level", { header: () => t("question_bank.fields.grade_level") }),
      col.accessor("exam_type_id", {
        header: () => t("question_bank.fields.exam_type_id"),
        cell: ({ getValue }) => typeName.get(getValue()) ?? "–",
      }),
      col.display({
        id: "owner",
        header: () => t("question_bank.fields.owner"),
        cell: ({ row }) => row.original.owner_name ?? row.original.owner_username,
      }),
      col.display({
        id: "actions",
        header: () => <span className="sr-only">{t("question_bank.actions.column")}</span>,
        cell: ({ row }) => <PackageMenu pkg={row.original} timeZone={timeZone} />,
      }),
    ]);
  }, [subjects, examTypes, timeZone, t]);
}

export default function PackagesPage({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const canCreate = useCan("questions:create");
  const pager = useCursorPager();
  const [search, setSearch] = useState("");
  const q = useDebounced(search.trim());
  const packages = usePackages({ q, pageSize: pager.pageSize, cursor: pager.cursor });
  const { subjects, examTypes } = usePackageOptions();
  const columns = useColumns(subjects.data ?? NO_ITEMS, examTypes.data ?? NO_ITEMS, timeZone);
  const [creating, setCreating] = useState(false);

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-title-lg font-semibold text-foreground">{t("question_bank.title")}</h1>
        {canCreate ? (
          <Button onClick={() => setCreating(true)}>{t("question_bank.package.create")}</Button>
        ) : null}
      </div>
      <Input
        type="search"
        className="max-w-sm"
        aria-label={t("question_bank.package.search")}
        placeholder={t("question_bank.package.search")}
        value={search}
        onChange={(event) => {
          setSearch(event.target.value);
          pager.reset();
        }}
      />
      <DataTable
        caption={t("question_bank.title")}
        columns={columns}
        data={packages.data?.items ?? []}
        getRowId={(pkg) => pkg.id}
        loading={packages.isPending}
        error={packages.error ? errorMessage(packages.error) : null}
        onRetry={() => void packages.refetch()}
        emptyText={t(q ? "question_bank.package.empty_search" : "question_bank.package.empty")}
        pagination={{ pager, nextCursor: packages.data?.next_cursor ?? null }}
      />
      {creating ? (
        <CreatePackageDialog
          onClose={() => setCreating(false)}
          onCreated={(pkg) => void navigate(packagePath(pkg.id))}
        />
      ) : null}
    </section>
  );
}
