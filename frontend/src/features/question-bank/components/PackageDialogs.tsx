// Dialog paket soal (PRD QB-01; Q-125): buat, ubah nama, salin, dan hapus. Mapel, tingkat, dan jenis
// ujian menentukan kode, jadi hanya nama yang dapat diubah setelah paket dibuat.
import { Controller, useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";

import { errorMessage } from "@/shared/lib/api-client";
import { applyServerErrors, fieldErrors, zodResolver } from "@/shared/lib/form";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { OptionSelect } from "@/shared/ui/option-select";
import { SearchableSelect } from "@/shared/ui/searchable-select";
import { toast } from "@/shared/ui/toast";

import type { CodedItem, QuestionPackage } from "../api";
import {
  useCopyPackage,
  useCreatePackage,
  useDeletePackage,
  usePackageOptions,
  useRenamePackage,
} from "../queries";

const required = z.string().trim().min(1, "required");
const createSchema = z.object({
  name: required,
  subject_id: required,
  grade_level: required,
  exam_type_id: required,
});
type CreateValues = z.infer<typeof createSchema>;
const CREATE_FIELDS = ["name", "subject_id", "grade_level", "exam_type_id"] as const;

const NAME_ONLY = ["name"] as const;

/** Tingkat 1–12 (Q-125); server menolak tingkat di luar jenjang sekolah. */
const GRADES = Array.from({ length: 12 }, (_, index) => String(index + 1));

const NO_ITEMS: CodedItem[] = [];
const toOptions = (items: readonly CodedItem[]) =>
  items.map((item) => ({ value: item.id, label: `${item.code} – ${item.name}` }));

/** Galat yang tidak dapat ditunjukkan di field tampil sebagai pesan umum. */
const generalError = (error: unknown, known: readonly string[]) =>
  error && !fieldErrors(error).some(({ field }) => known.includes(field))
    ? errorMessage(error)
    : null;

function NameField({ field, error }: { field: object; error: string | undefined }) {
  const { t } = useTranslation();
  const id = "package-name";
  return (
    <FormField id={id} label={t("question_bank.fields.name")} error={error}>
      <Input
        {...field}
        id={id}
        aria-required
        aria-invalid={Boolean(error)}
        aria-describedby={describedBy(id, { error })}
      />
    </FormField>
  );
}

export function CreatePackageDialog({
  onCreated,
  onClose,
}: {
  onCreated: (pkg: QuestionPackage) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const create = useCreatePackage();
  const { subjects, examTypes } = usePackageOptions();
  const form = useForm<CreateValues>({
    resolver: zodResolver(createSchema),
    defaultValues: { name: "", subject_id: "", grade_level: "", exam_type_id: "" },
  });
  const { isDirty } = form.formState;
  const optionError = subjects.error ?? examTypes.error;

  const submit = form.handleSubmit(async (values) => {
    try {
      const pkg = await create.mutateAsync({ ...values, grade_level: Number(values.grade_level) });
      toast.add({ title: t("question_bank.package.created", { code: pkg.code }), type: "success" });
      onCreated(pkg);
    } catch (error) {
      applyServerErrors(error, form.setError, CREATE_FIELDS);
    }
  });
  const coded = (name: "subject_id" | "exam_type_id", items: readonly CodedItem[]) => (
    <Controller
      control={form.control}
      name={name}
      render={({ field, fieldState }) => (
        <FormField
          id={`package-${name}`}
          label={t(`question_bank.fields.${name}`)}
          error={fieldState.error?.message}
        >
          <SearchableSelect
            id={`package-${name}`}
            value={field.value || null}
            onChange={(value) => field.onChange(value ?? "")}
            options={toOptions(items)}
            emptyText={t("question_bank.package.no_options")}
            invalid={fieldState.invalid}
            describedBy={describedBy(`package-${name}`, { error: fieldState.error })}
            required
          />
        </FormField>
      )}
    />
  );
  const subjectField = coded("subject_id", subjects.data ?? NO_ITEMS);
  const examTypeField = coded("exam_type_id", examTypes.data ?? NO_ITEMS);

  return (
    <FormDialog
      open
      title={t("question_bank.package.create_title")}
      description={t("question_bank.package.create_description")}
      submitLabel={t("question_bank.package.create")}
      dirty={isDirty}
      pending={create.isPending}
      error={optionError ? errorMessage(optionError) : generalError(create.error, CREATE_FIELDS)}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      <Controller
        control={form.control}
        name="name"
        render={({ field, fieldState }) => (
          <NameField field={field} error={fieldState.error?.message} />
        )}
      />
      {subjectField}
      <Controller
        control={form.control}
        name="grade_level"
        render={({ field, fieldState }) => (
          <FormField
            id="package-grade_level"
            label={t("question_bank.fields.grade_level")}
            error={fieldState.error?.message}
          >
            <OptionSelect
              id="package-grade_level"
              value={field.value || null}
              onChange={field.onChange}
              invalid={fieldState.invalid}
              placeholder={t("question_bank.package.choose_grade")}
              options={GRADES.map((grade) => ({ value: grade, label: grade }))}
            />
          </FormField>
        )}
      />
      {examTypeField}
    </FormDialog>
  );
}

export function RenamePackageDialog({
  pkg,
  onClose,
}: {
  pkg: QuestionPackage;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const rename = useRenamePackage(pkg.id);
  const form = useForm<{ name: string }>({
    resolver: zodResolver(z.object({ name: required })),
    defaultValues: { name: pkg.name },
  });
  const { isDirty } = form.formState;
  const submit = form.handleSubmit(async ({ name }) => {
    try {
      await rename.mutateAsync(name);
      onClose();
    } catch (error) {
      applyServerErrors(error, form.setError, NAME_ONLY);
    }
  });
  return (
    <FormDialog
      open
      title={t("question_bank.package.rename_title", { name: pkg.name })}
      description={t("question_bank.package.rename_description", { code: pkg.code })}
      submitLabel={t("question_bank.package.rename")}
      dirty={isDirty}
      pending={rename.isPending}
      error={generalError(rename.error, NAME_ONLY)}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      <Controller
        control={form.control}
        name="name"
        render={({ field, fieldState }) => (
          <NameField field={field} error={fieldState.error?.message} />
        )}
      />
    </FormDialog>
  );
}

export function CopyPackageDialog({
  pkg,
  onCopied,
  onClose,
}: {
  pkg: QuestionPackage;
  onCopied?: (copy: QuestionPackage) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const copy = useCopyPackage();
  const confirm = () =>
    copy.mutate(pkg.id, {
      onSuccess: (result) => {
        toast.add({
          title: t("question_bank.package.copied", { code: result.code }),
          type: "success",
        });
        onClose();
        onCopied?.(result);
      },
    });
  return (
    <ConfirmDialog
      open
      title={t("question_bank.package.copy_title", { name: pkg.name })}
      description={t("question_bank.package.copy_description")}
      confirmLabel={t("question_bank.package.copy")}
      pending={copy.isPending}
      error={copy.error ? errorMessage(copy.error) : null}
      onConfirm={confirm}
      onCancel={onClose}
    />
  );
}

export function DeletePackageDialog({
  pkg,
  onDeleted,
  onClose,
}: {
  pkg: QuestionPackage;
  onDeleted?: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const remove = useDeletePackage();
  const inUse = fieldErrors(remove.error).some(({ code }) => code === "in_use");
  return (
    <ConfirmDialog
      open
      destructive
      title={t("question_bank.package.delete_title", { name: pkg.name })}
      description={t("question_bank.package.delete_description")}
      confirmLabel={t("question_bank.actions.delete")}
      pending={remove.isPending}
      error={
        inUse ? t("question_bank.package.in_use") : remove.error ? errorMessage(remove.error) : null
      }
      onConfirm={() =>
        remove.mutate(pkg.id, {
          onSuccess: () => {
            onClose();
            onDeleted?.();
          },
        })
      }
      onCancel={onClose}
    />
  );
}
