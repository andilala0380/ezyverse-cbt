// Tab *Info & Penilaian* (PRD EXM-01, EXM-02; Q-139 opsi a): judul, mapel, jenis ujian, paket,
// durasi, lalu lima kartu pengaturan 5/3/2 kolom. Paket disaring menurut mapel dan jenis ujian
// yang dipilih; memilih paket mengisi mapel dan jenis ujiannya, karena server mewajibkan keduanya
// sama dengan paket.
import type { ReactNode } from "react";
import { Controller, type UseFormReturn } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { describedBy, FormField } from "@/shared/ui/form-field";
import { CheckCircleIcon, EyeIcon, KeyIcon, ShuffleIcon } from "@/shared/ui/icons";
import { Input } from "@/shared/ui/input";
import type { Option } from "@/shared/ui/option-select";
import { SearchableSelect } from "@/shared/ui/searchable-select";
import { SettingCard } from "@/shared/ui/setting-card";
import { Switch } from "@/shared/ui/switch";

import type { CodedItem, QuestionPackage } from "../api";
import type { ExamFormValues } from "../schema";

type SwitchSetting = "shuffle_questions" | "shuffle_options" | "show_score" | "show_token";

const SWITCHES: { name: SwitchSetting; icon: ReactNode }[] = [
  { name: "shuffle_questions", icon: <ShuffleIcon /> },
  { name: "shuffle_options", icon: <ShuffleIcon /> },
  { name: "show_score", icon: <EyeIcon /> },
  { name: "show_token", icon: <KeyIcon /> },
];

const NUMERIC = "numeric" as const;

const codedOptions = (items: readonly CodedItem[]): Option[] =>
  items.map((item) => ({ value: item.id, label: `${item.code} · ${item.name}` }));

export function InfoTab({
  form,
  subjects,
  examTypes,
  packages,
  readOnly,
}: {
  form: UseFormReturn<ExamFormValues>;
  subjects: readonly CodedItem[];
  examTypes: readonly CodedItem[];
  packages: readonly QuestionPackage[];
  readOnly: boolean;
}) {
  const { t } = useTranslation();
  const { control, formState, setValue, watch } = form;
  const errors = formState.errors;
  const subjectId = watch("subject_id");
  const examTypeId = watch("exam_type_id");
  const packageId = watch("package_id");
  const dirty = { shouldDirty: true, shouldValidate: formState.isSubmitted } as const;

  const matching = packages.filter(
    (item) =>
      (!subjectId || item.subject_id === subjectId) &&
      (!examTypeId || item.exam_type_id === examTypeId),
  );
  const packageOptions = matching.map((item) => ({
    value: item.id,
    label: `${item.code} · ${item.name}`,
  }));
  const clearMismatchedPackage = (next: { subject?: string; examType?: string }) => {
    const current = packages.find((item) => item.id === packageId);
    if (!current) return;
    const subject = next.subject ?? subjectId;
    const examType = next.examType ?? examTypeId;
    if (
      (subject && current.subject_id !== subject) ||
      (examType && current.exam_type_id !== examType)
    ) {
      setValue("package_id", "", dirty);
    }
  };

  const textField = (
    name: "title" | "duration_minutes",
    props: { inputMode?: "numeric"; hint?: string },
  ) => {
    const id = `exam-${name}`;
    const error = errors[name]?.message;
    return (
      <Controller
        control={control}
        name={name}
        render={({ field }) => (
          <FormField id={id} label={t(`exams.fields.${name}`)} hint={props.hint} error={error}>
            <Input
              id={id}
              {...field}
              inputMode={props.inputMode}
              readOnly={readOnly}
              aria-invalid={error ? true : undefined}
              aria-describedby={describedBy(id, { hint: props.hint, error })}
            />
          </FormField>
        )}
      />
    );
  };

  const selectField = (
    name: "subject_id" | "exam_type_id" | "package_id",
    label: string,
    options: readonly Option[],
    onPick: (value: string) => void,
    hint?: string,
  ) => {
    const id = `exam-${name}`;
    const error = errors[name]?.message;
    return (
      <Controller
        control={control}
        name={name}
        render={({ field }) => (
          <FormField id={id} label={label} hint={hint} error={error}>
            <SearchableSelect
              id={id}
              options={options}
              value={field.value || null}
              onChange={(value) => onPick(value ?? "")}
              emptyText={t("exams.form.no_options")}
              disabled={readOnly}
              invalid={Boolean(error)}
            />
          </FormField>
        )}
      />
    );
  };

  const pickSubject = (value: string) => {
    setValue("subject_id", value, dirty);
    clearMismatchedPackage({ subject: value });
  };
  const pickExamType = (value: string) => {
    setValue("exam_type_id", value, dirty);
    clearMismatchedPackage({ examType: value });
  };
  const pickPackage = (value: string) => {
    setValue("package_id", value, dirty);
    const picked = packages.find((item) => item.id === value);
    if (picked) {
      setValue("subject_id", picked.subject_id, dirty);
      setValue("exam_type_id", picked.exam_type_id, dirty);
    }
  };
  const titleField = textField("title", {});
  const subjectField = selectField(
    "subject_id",
    t("exams.fields.subject"),
    codedOptions(subjects),
    pickSubject,
  );
  const examTypeField = selectField(
    "exam_type_id",
    t("exams.fields.exam_type"),
    codedOptions(examTypes),
    pickExamType,
  );
  const packageField = selectField(
    "package_id",
    t("exams.fields.package"),
    packageOptions,
    pickPackage,
    t("exams.hints.package"),
  );
  const durationField = textField("duration_minutes", {
    inputMode: NUMERIC,
    hint: t("exams.hints.duration"),
  });

  return (
    <div className="flex flex-col gap-6">
      <div className="grid gap-4 md:grid-cols-2">
        <div className="md:col-span-2">{titleField}</div>
        {subjectField}
        {examTypeField}
        {packageField}
        {durationField}
      </div>

      <section aria-labelledby="exam-settings-title" className="flex flex-col gap-3">
        <h2 id="exam-settings-title" className="text-sm font-semibold text-foreground">
          {t("exams.settings.title")}
        </h2>
        <div className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-5">
          <Controller
            control={control}
            name="kkm"
            render={({ field }) => (
              <SettingCard
                icon={<CheckCircleIcon />}
                title={t("exams.settings.kkm.title")}
                description={t("exams.settings.kkm.description")}
                error={
                  errors.kkm?.message
                    ? t(`common.validation.${errors.kkm.message}`, {
                        defaultValue: t("common.validation.invalid"),
                      })
                    : undefined
                }
              >
                {(a11y) => (
                  <Input
                    {...field}
                    {...a11y}
                    inputMode={NUMERIC}
                    className="h-8 w-16 text-center"
                    readOnly={readOnly}
                    aria-invalid={errors.kkm ? true : undefined}
                  />
                )}
              </SettingCard>
            )}
          />
          {SWITCHES.map(({ name, icon }) => (
            <Controller
              key={name}
              control={control}
              name={name}
              render={({ field }) => (
                <SettingCard
                  icon={icon}
                  title={t(`exams.settings.${name}.title`)}
                  description={t(`exams.settings.${name}.description`)}
                >
                  {(a11y) => (
                    <Switch
                      {...a11y}
                      checked={field.value}
                      onCheckedChange={(checked) => field.onChange(checked)}
                      disabled={readOnly}
                    />
                  )}
                </SettingCard>
              )}
            />
          ))}
        </div>
      </section>
    </div>
  );
}
