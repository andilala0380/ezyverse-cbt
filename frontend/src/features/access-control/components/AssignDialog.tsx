// Penugasan baru (Q-096): pengguna, peran, cakupan `tenant` (Q-108 a), dan masa berlaku.
// Pelanggaran batasan (`constraint_violation`, Q-061) ditampilkan dengan pesan server.
import { useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { applyServerErrors, zodResolver } from "@/shared/lib/form";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { OptionSelect } from "@/shared/ui/option-select";

import type { Role } from "../api";
import { useCreateAssignment } from "../queries";
import { assignSchema, toRfc3339, type AssignValues } from "../schema";
import { UserPicker } from "./pickers";

const FIELDS = ["user_id", "role_id", "valid_from", "valid_until"] as const;
const VALIDITY_FIELDS = ["valid_from", "valid_until"] as const;

export function AssignDialog({ roles, onClose }: { roles: readonly Role[]; onClose: () => void }) {
  const { t } = useTranslation();
  const create = useCreateAssignment();
  const [error, setError] = useState<string | null>(null);
  const form = useForm<AssignValues>({
    resolver: zodResolver(assignSchema),
    defaultValues: { user_id: "", role_id: "", valid_from: "", valid_until: "" },
  });
  const { errors, isDirty } = form.formState;
  // Semua peran ditampilkan; SSD, kardinalitas, dan peran yang tidak dapat ditugaskan diperiksa
  // server (PRD 3.4, Q-061).
  const roleOptions = roles.map((role) => ({ value: role.id, label: role.name }));

  const submit = form.handleSubmit(async (values) => {
    setError(null);
    try {
      await create.mutateAsync({
        user_id: values.user_id,
        role_id: values.role_id,
        scope: { type: "tenant" },
        valid_from: toRfc3339(values.valid_from),
        valid_until: toRfc3339(values.valid_until),
      });
      onClose();
    } catch (e) {
      if (!applyServerErrors(e, form.setError, FIELDS)) setError(errorMessage(e));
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
      <p className="text-sm text-muted-foreground">{t("access.assign.scope_tenant")}</p>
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
