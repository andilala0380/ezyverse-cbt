// Buat dan ubah ujian (PRD EXM-01..08; Q-139 opsi a): form halaman penuh dengan dua tab di `?tab=`
// (*Info & Penilaian*, *Jadwal & Peserta*). Galat 422 dipetakan ke field; tab yang berisi galat
// ditandai, dan tab pertama yang bergalat dibuka. Tanpa izin simpan, form tampil hanya-baca.
import { useEffect, useState } from "react";
import { Controller, useForm, type FieldPath } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { Link, useBlocker, useNavigate, useParams, useSearchParams } from "react-router";

import { Loading } from "@/app/guards/Loading";
import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { fieldErrors, zodResolver } from "@/shared/lib/form";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { AlertIcon } from "@/shared/ui/icons";
import { Label } from "@/shared/ui/label";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/shared/ui/tabs";
import { toast } from "@/shared/ui/toast";

import type { CodedItem, Exam, QuestionPackage, SchoolClass, SlotItem } from "../api";
import { InfoTab } from "../components/InfoTab";
import { ScheduleTab } from "../components/ScheduleTab";
import { usePackages, useExam, useExamOptions, useSaveExam, useScheduleOptions } from "../queries";
import {
  EMPTY_EXAM,
  EXAM_TABS,
  examBody,
  examSchema,
  formPath,
  formValues,
  INFO_TAB,
  isFormPath,
  SCHEDULE_TAB,
  tabOf,
  type ExamFormValues,
  type ExamTab,
} from "../schema";

const EXAMS_PATH = "/admin/exams";
const NONE: never[] = [];

type Options = {
  subjects: readonly CodedItem[];
  examTypes: readonly CodedItem[];
  packages: readonly QuestionPackage[];
  sessionSlots: readonly SlotItem[];
  classes: readonly SchoolClass[];
};

function ExamForm({
  exam,
  options,
  timeZone,
}: {
  exam: Exam | null;
  options: Options;
  timeZone: string | undefined;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const canCreate = useCan("exams:create");
  const canUpdate = useCan("exams:update");
  const readOnly = exam ? !canUpdate : !canCreate;
  const save = useSaveExam(exam?.id);
  const form = useForm<ExamFormValues>({
    resolver: zodResolver(examSchema),
    defaultValues: exam ? formValues(exam, timeZone) : EMPTY_EXAM,
  });
  const { errors, isDirty } = form.formState;
  const [generalError, setGeneralError] = useState<string | null>(null);
  const [createdId, setCreatedId] = useState<string | null>(null);

  const requested = params.get("tab");
  const tab = EXAM_TABS.find((item) => item === requested) ?? "info";
  const openTab = (next: ExamTab) => setParams({ tab: next }, { replace: true });
  const errorPaths = Object.keys(errors);
  const tabHasError = (item: ExamTab) => errorPaths.some((path) => tabOf(path) === item);

  // Perubahan yang belum disimpan tidak hilang diam-diam saat pindah halaman (ganti tab tidak).
  const blocker = useBlocker(
    ({ currentLocation, nextLocation }) =>
      isDirty && currentLocation.pathname !== nextLocation.pathname,
  );

  // Ujian baru: pindah ke alamatnya setelah form di-reset, agar penjaga perubahan tidak menahan.
  useEffect(() => {
    if (createdId && !isDirty) void navigate(`${EXAMS_PATH}/${createdId}`, { replace: true });
  }, [createdId, isDirty, navigate]);

  const openFirstError = (paths: readonly string[]) => {
    const first = EXAM_TABS.find((item) => paths.some((path) => tabOf(path) === item));
    if (first) openTab(first);
  };

  const submit = form.handleSubmit(
    async (values) => {
      setGeneralError(null);
      try {
        const saved = await save.mutateAsync(examBody(values, timeZone, exam !== null));
        toast.add({ title: t("exams.form.saved", { name: saved.title }), type: "success" });
        form.reset(formValues(saved, timeZone));
        if (!exam) setCreatedId(saved.id);
      } catch (error) {
        const mapped = fieldErrors(error)
          .map(({ field, code }) => ({ path: formPath(field), code }))
          .filter(({ path }) => isFormPath(path));
        for (const { path, code } of mapped) {
          form.setError(path as FieldPath<ExamFormValues>, { type: "server", message: code });
        }
        if (mapped.length) openFirstError(mapped.map(({ path }) => path));
        else setGeneralError(errorMessage(error));
      }
    },
    (invalid) => openFirstError(Object.keys(invalid)),
  );

  const tabLabel = (item: ExamTab) => (
    <span className="inline-flex items-center gap-1.5">
      {t(`exams.tabs.${item}`)}
      {tabHasError(item) ? (
        <>
          <AlertIcon className="size-4 text-destructive" aria-hidden="true" />
          <span className="sr-only">{t("exams.form.tab_has_errors")}</span>
        </>
      ) : null}
    </span>
  );

  return (
    <form className="flex flex-col gap-4" noValidate onSubmit={(event) => void submit(event)}>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-col gap-1">
          <Link to={EXAMS_PATH} className="text-sm text-muted-foreground hover:text-foreground">
            {t("exams.form.back")}
          </Link>
          <h1 className="text-title-lg font-semibold text-foreground">
            {exam ? t("exams.form.edit_title", { name: exam.title }) : t("exams.form.create_title")}
          </h1>
        </div>
        {readOnly ? null : (
          <div className="flex items-center gap-2">
            <Button type="button" variant="outline" onClick={() => void navigate(EXAMS_PATH)}>
              {t("common.actions.cancel")}
            </Button>
            <Button type="submit" disabled={save.isPending}>
              {save.isPending ? t("exams.form.saving") : t("exams.form.submit")}
            </Button>
          </div>
        )}
      </div>

      {readOnly ? (
        <p role="status" className="rounded-lg border border-border bg-muted px-3 py-2 text-sm">
          {t("exams.form.read_only")}
        </p>
      ) : null}
      {generalError ? (
        <p role="alert" className="text-sm text-destructive">
          {generalError}
        </p>
      ) : null}

      {exam ? (
        <div className="flex flex-wrap items-center gap-x-6 gap-y-2 rounded-lg border border-border p-3">
          <span className="text-sm text-muted-foreground">
            {t("exams.fields.token")}{" "}
            <span className="font-mono text-base tracking-widest text-foreground">
              {exam.token}
            </span>
          </span>
          <span className="text-sm text-muted-foreground">
            {t("exams.form.question_count", { total: exam.question_count })}
          </span>
          {readOnly ? null : (
            <Controller
              control={form.control}
              name="regenerate_token"
              render={({ field }) => (
                <div className="flex items-center gap-2">
                  <Checkbox
                    id="exam-regenerate-token"
                    checked={field.value}
                    onCheckedChange={(checked) => field.onChange(checked)}
                  />
                  <Label htmlFor="exam-regenerate-token" className="font-normal">
                    {t("exams.form.regenerate_token")}
                  </Label>
                </div>
              )}
            />
          )}
        </div>
      ) : null}

      <Tabs value={tab} onValueChange={(value) => openTab(value as ExamTab)}>
        <TabsList variant="line">
          {EXAM_TABS.map((item) => (
            <TabsTrigger key={item} value={item}>
              {tabLabel(item)}
            </TabsTrigger>
          ))}
        </TabsList>
        {/* Kedua tab tetap terpasang agar isian dan galat tab lain tidak hilang saat berpindah. */}
        <TabsContent value={INFO_TAB} keepMounted className="pt-4">
          <InfoTab
            form={form}
            subjects={options.subjects}
            examTypes={options.examTypes}
            packages={options.packages}
            readOnly={readOnly}
          />
        </TabsContent>
        <TabsContent value={SCHEDULE_TAB} keepMounted className="pt-4">
          <ScheduleTab
            form={form}
            sessionSlots={options.sessionSlots}
            classes={options.classes}
            timeZone={timeZone}
            readOnly={readOnly}
          />
        </TabsContent>
      </Tabs>

      {blocker.state === "blocked" ? (
        <ConfirmDialog
          open
          destructive
          title={t("common.discard.title")}
          description={t("common.discard.description")}
          confirmLabel={t("common.discard.confirm")}
          onConfirm={() => blocker.proceed()}
          onCancel={() => blocker.reset()}
        />
      ) : null}
    </form>
  );
}

export default function ExamFormPage({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const { id } = useParams();
  const exam = useExam(id);
  const { subjects, examTypes } = useExamOptions();
  const { sessionSlots, classes } = useScheduleOptions();
  const packages = usePackages();
  const optionQueries = [subjects, examTypes, packages, sessionSlots, classes];
  const optionError = optionQueries.find((query) => query.error)?.error;

  if (id !== undefined && exam.isPending) return <Loading />;
  if (id !== undefined && exam.error) {
    return (
      <div role="alert" className="flex flex-col items-start gap-2 text-sm text-destructive">
        {errorMessage(exam.error)}
        <Button variant="outline" onClick={() => void exam.refetch()}>
          {t("common.actions.retry")}
        </Button>
      </div>
    );
  }
  return (
    <section className="flex flex-col gap-4">
      {optionError ? (
        <div role="alert" className="flex flex-wrap items-center gap-2 text-sm text-destructive">
          {t("exams.form.options_failed", { message: errorMessage(optionError) })}
          <Button
            variant="outline"
            size="sm"
            onClick={() => optionQueries.forEach((query) => void query.refetch())}
          >
            {t("common.actions.retry")}
          </Button>
        </div>
      ) : null}
      <ExamForm
        key={exam.data?.id ?? "new"}
        exam={exam.data ?? null}
        timeZone={timeZone}
        options={{
          subjects: subjects.data ?? NONE,
          examTypes: examTypes.data ?? NONE,
          packages: packages.data ?? NONE,
          sessionSlots: sessionSlots.data ?? NONE,
          classes: classes.data ?? NONE,
        }}
      />
    </section>
  );
}
