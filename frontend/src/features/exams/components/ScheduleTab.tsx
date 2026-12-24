// Tab *Jadwal & Peserta* (PRD EXM-05..08; Q-139 opsi a): jendela waktu per sesi dalam zona waktu
// tenant, kelas peserta per tingkat, peserta khusus agama, dan Potong Waktu Keterlambatan.
import { Controller, useFieldArray, type UseFormReturn } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { XIcon } from "@/shared/ui/icons";
import { Input } from "@/shared/ui/input";
import { Label } from "@/shared/ui/label";
import { OptionSelect } from "@/shared/ui/option-select";
import { Switch } from "@/shared/ui/switch";

import type { SchoolClass, SlotItem } from "../api";
import type { ExamFormValues } from "../schema";

import { ClassPicker } from "./ClassPicker";

const collator = new Intl.Collator("id", { numeric: true, sensitivity: "base" });
const EMPTY_WINDOW = { session_slot_id: "", starts_at: "", ends_at: "" };
const WINDOW_TIMES = ["starts_at", "ends_at"] as const;
const RELIGION_MODES = ["all", "specific"] as const;
const IDS = {
  classesTitle: "exam-classes-title",
  classesError: "exam-classes-error",
  religion: "exam-religion",
  religionMode: "exam-religion-mode",
  lateCut: "exam-late-cut",
  lateCutHint: "exam-late-cut-hint",
} as const;

export function ScheduleTab({
  form,
  sessionSlots,
  classes,
  timeZone,
  readOnly,
}: {
  form: UseFormReturn<ExamFormValues>;
  sessionSlots: readonly SlotItem[];
  classes: readonly SchoolClass[];
  timeZone: string | undefined;
  readOnly: boolean;
}) {
  const { t } = useTranslation();
  const { control, formState, watch } = form;
  const errors = formState.errors;
  const windows = useFieldArray({ control, name: "session_windows" });
  const religionMode = watch("religion_mode");
  const slotOptions = [...sessionSlots]
    .sort((a, b) => collator.compare(a.name, b.name))
    .map((slot) => ({ value: slot.id, label: slot.name }));
  const zone = timeZone ?? Intl.DateTimeFormat().resolvedOptions().timeZone;
  const classError = errors.class_ids?.message ?? errors.class_ids?.root?.message;

  return (
    <div className="flex flex-col gap-8">
      <section aria-labelledby="exam-windows-title" className="flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 id="exam-windows-title" className="text-sm font-semibold text-foreground">
              {t("exams.windows.title")}
            </h2>
            <p className="text-xs text-muted-foreground">{t("exams.windows.zone", { zone })}</p>
          </div>
          {readOnly ? null : (
            <Button type="button" variant="outline" onClick={() => windows.append(EMPTY_WINDOW)}>
              {t("exams.windows.add")}
            </Button>
          )}
        </div>
        {windows.fields.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("exams.windows.empty")}</p>
        ) : (
          <ol className="flex flex-col gap-3">
            {windows.fields.map((row, index) => {
              const rowErrors = errors.session_windows?.[index];
              const slotId = `exam-window-${index}-slot`;
              const slotError = rowErrors?.session_slot_id?.message;
              return (
                <li
                  key={row.id}
                  className="grid items-start gap-3 rounded-lg border border-border p-3 md:grid-cols-[1fr_1fr_1fr_auto]"
                >
                  <Controller
                    control={control}
                    name={`session_windows.${index}.session_slot_id`}
                    render={({ field }) => (
                      <FormField id={slotId} label={t("exams.windows.slot")} error={slotError}>
                        <OptionSelect
                          id={slotId}
                          options={slotOptions}
                          value={field.value || null}
                          onChange={field.onChange}
                          placeholder={t("exams.windows.slot_placeholder")}
                          disabled={readOnly}
                          invalid={Boolean(slotError)}
                        />
                      </FormField>
                    )}
                  />
                  {WINDOW_TIMES.map((name) => {
                    const id = `exam-window-${index}-${name}`;
                    const error = rowErrors?.[name]?.message;
                    return (
                      <Controller
                        key={name}
                        control={control}
                        name={`session_windows.${index}.${name}`}
                        render={({ field }) => (
                          <FormField id={id} label={t(`exams.windows.${name}`)} error={error}>
                            <Input
                              id={id}
                              type="datetime-local"
                              {...field}
                              readOnly={readOnly}
                              aria-invalid={error ? true : undefined}
                              aria-describedby={describedBy(id, { error })}
                            />
                          </FormField>
                        )}
                      />
                    );
                  })}
                  {readOnly ? null : (
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon"
                      className="md:mt-6"
                      aria-label={t("exams.windows.remove", { number: index + 1 })}
                      onClick={() => windows.remove(index)}
                    >
                      <XIcon aria-hidden="true" />
                    </Button>
                  )}
                </li>
              );
            })}
          </ol>
        )}
      </section>

      <section className="flex flex-col gap-3">
        <h2 id={IDS.classesTitle} className="text-sm font-semibold text-foreground">
          {t("exams.classes.title")}
        </h2>
        <Controller
          control={control}
          name="class_ids"
          render={({ field }) => (
            <ClassPicker
              classes={classes}
              value={field.value}
              onChange={field.onChange}
              disabled={readOnly}
              invalid={Boolean(classError)}
              labelledBy={IDS.classesTitle}
              describedBy={classError ? IDS.classesError : undefined}
            />
          )}
        />
        {classError ? (
          <p id={IDS.classesError} role="alert" className="text-xs text-destructive">
            {t(`common.validation.${classError}`, {
              defaultValue: t("common.validation.invalid"),
            })}
          </p>
        ) : null}
      </section>

      <section className="grid gap-4 md:grid-cols-2">
        <Controller
          control={control}
          name="religion_mode"
          render={({ field }) => (
            <FormField id={IDS.religionMode} label={t("exams.fields.religion")}>
              <OptionSelect
                id={IDS.religionMode}
                options={RELIGION_MODES.map((mode) => ({
                  value: mode,
                  label: t(`exams.religion.${mode}`),
                }))}
                value={field.value}
                onChange={field.onChange}
                disabled={readOnly}
              />
            </FormField>
          )}
        />
        {religionMode === "specific" ? (
          <Controller
            control={control}
            name="religion"
            render={({ field }) => {
              const error = errors.religion?.message;
              const hint = t("exams.hints.religion");
              return (
                <FormField
                  id={IDS.religion}
                  label={t("exams.fields.religion_name")}
                  hint={hint}
                  error={error}
                >
                  <Input
                    id={IDS.religion}
                    {...field}
                    readOnly={readOnly}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={describedBy(IDS.religion, { hint, error })}
                  />
                </FormField>
              );
            }}
          />
        ) : null}
      </section>

      <Controller
        control={control}
        name="late_cut"
        render={({ field }) => (
          <div className="flex items-start gap-3">
            <Switch
              id={IDS.lateCut}
              checked={field.value}
              onCheckedChange={(checked) => field.onChange(checked)}
              disabled={readOnly}
              aria-describedby={IDS.lateCutHint}
            />
            <div className="flex flex-col gap-0.5">
              <Label htmlFor={IDS.lateCut}>{t("exams.fields.late_cut")}</Label>
              <p id={IDS.lateCutHint} className="text-xs text-muted-foreground">
                {t("exams.hints.late_cut")}
              </p>
            </div>
          </div>
        )}
      />
    </div>
  );
}
