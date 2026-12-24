// Penugasan baru (Q-096, Q-140 a): pengguna, peran, cakupan beserta rujukannya, dan masa berlaku.
// Galat 422 dan rujukan yang tidak ada (404 `exam`/`class`/`subject`) tampil di field-nya; sesi
// atau ruang yang tidak dipakai ujian (`prerequisite_scope`, Q-061) di field sesi/ruang;
// pelanggaran batasan lain ditampilkan dengan pesan server.
import { useState } from "react";
import { Controller, useForm, useWatch, type UseFormSetError } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { fieldErrors, zodResolver } from "@/shared/lib/form";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { OptionSelect } from "@/shared/ui/option-select";

import type { Role } from "../api";
import { useCreateAssignment } from "../queries";
import {
  assignSchema,
  EMPTY_ASSIGN,
  formField,
  scopeBody,
  toRfc3339,
  type AssignValues,
  type ScopeType,
} from "../schema";
import { UserPicker } from "./pickers";
import { ScopeFields } from "./scope";

const FIELDS = [
  "user_id",
  "role_id",
  "scope_type",
  "exam_id",
  "session_slot_id",
  "room_id",
  "class_id",
  "subject_id",
  "valid_from",
  "valid_until",
] as const satisfies readonly (keyof AssignValues)[];
type Field = (typeof FIELDS)[number];
const VALIDITY_FIELDS = ["valid_from", "valid_until"] as const;

/** Entitas 404 → field rujukannya. */
const NOT_FOUND_FIELD: Record<string, Field> = {
  user: "user_id",
  role: "role_id",
  exam: "exam_id",
  class: "class_id",
  subject: "subject_id",
};

/** Field yang menampung `prerequisite_scope` per jenis cakupan (PRD 3.4). */
const PREREQUISITE_FIELD: Partial<Record<ScopeType, Field>> = {
  exam_session: "session_slot_id",
  exam_room: "room_id",
};

function isField(name: string): name is Field {
  return (FIELDS as readonly string[]).includes(name);
}

/** Galat server ke field form; `false` bila tidak ada yang cocok (pesan umum). */
function applyAssignErrors(
  error: unknown,
  scopeType: ScopeType,
  setError: UseFormSetError<AssignValues>,
): boolean {
  let mapped = false;
  for (const { field, code } of fieldErrors(error)) {
    const name = formField(field);
    if (!isField(name)) continue;
    setError(name, { type: "server", message: code });
    mapped = true;
  }
  if (mapped || !(error instanceof ApiError)) return mapped;
  if (error.code === "not_found") {
    const name = NOT_FOUND_FIELD[String(error.details.entity)];
    if (!name) return false;
    setError(name, { type: "server", message: "not_found" });
    return true;
  }
  const prerequisite = PREREQUISITE_FIELD[scopeType];
  if (
    error.code === "constraint_violation" &&
    error.details.constraint === "prerequisite_scope" &&
    prerequisite
  ) {
    setError(prerequisite, { type: "server", message: "prerequisite_scope" });
    return true;
  }
  return false;
}

export function AssignDialog({ roles, onClose }: { roles: readonly Role[]; onClose: () => void }) {
  const { t } = useTranslation();
  const create = useCreateAssignment();
  const [error, setError] = useState<string | null>(null);
  const form = useForm<AssignValues>({
    resolver: zodResolver(assignSchema),
    defaultValues: EMPTY_ASSIGN,
  });
  const { errors, isDirty } = form.formState;
  const scopeType = useWatch({ control: form.control, name: "scope_type" });
  const examId = useWatch({ control: form.control, name: "exam_id" });
  // Semua peran ditampilkan; SSD, kardinalitas, dan peran yang tidak dapat ditugaskan diperiksa
  // server (PRD 3.4, Q-061).
  const roleOptions = roles.map((role) => ({ value: role.id, label: role.name }));

  const submit = form.handleSubmit(async (values) => {
    setError(null);
    try {
      await create.mutateAsync({
        user_id: values.user_id,
        role_id: values.role_id,
        scope: scopeBody(values),
        valid_from: toRfc3339(values.valid_from),
        valid_until: toRfc3339(values.valid_until),
      });
      onClose();
    } catch (e) {
      if (!applyAssignErrors(e, values.scope_type, form.setError)) setError(errorMessage(e));
    }
  });

  return (
    <FormDialog
      open
      title={t("access.assign.title")}
      description={t("access.assign.description")}
      submitLabel={t("access.assign.submit")}
      dirty={isDirty}
      pending={create.isPending}
      error={error}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      <Controller
        control={form.control}
        name="user_id"
        render={({ field }) => (
          <FormField
            id="assign-user"
            label={t("access.fields.user")}
            error={errors.user_id?.message}
          >
            <UserPicker
              id="assign-user"
              value={field.value || null}
              onChange={(value) => field.onChange(value ?? "")}
              invalid={!!errors.user_id}
            />
          </FormField>
        )}
      />
      <Controller
        control={form.control}
        name="role_id"
        render={({ field }) => (
          <FormField
            id="assign-role"
            label={t("access.fields.role")}
            error={errors.role_id?.message}
          >
            <OptionSelect
              id="assign-role"
              options={roleOptions}
              value={field.value || null}
              onChange={field.onChange}
              placeholder={t("access.assign.choose_role")}
              invalid={!!errors.role_id}
              className="w-full"
            />
          </FormField>
        )}
      />
      <ScopeFields
        control={form.control}
        errors={errors}
        setValue={form.setValue}
        scopeType={scopeType}
        examId={examId}
      />
      {VALIDITY_FIELDS.map((name) => (
        <Controller
          key={name}
          control={form.control}
          name={name}
          render={({ field }) => (
            <FormField
              id={`assign-${name}`}
              label={t(`access.fields.${name}`)}
              hint={t(`access.assign.${name}_hint`)}
              error={errors[name]?.message}
            >
              <Input
                id={`assign-${name}`}
                type="datetime-local"
                {...field}
                aria-invalid={!!errors[name]}
                aria-describedby={describedBy(`assign-${name}`, {
                  hint: true,
                  error: errors[name],
                })}
              />
            </FormField>
          )}
        />
      ))}
    </FormDialog>
  );
}
