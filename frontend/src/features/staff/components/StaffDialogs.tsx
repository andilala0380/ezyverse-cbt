// Dialog akun guru/staf (PRD MST-08; Q-142, Q-144): tambah, ubah nama, ganti password, dan password
// buatan server yang tampil sekali. Username dan peran hanya diisi saat membuat; peran sesudahnya
// diubah lewat Kontrol Akses.
import { Fragment, useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { applyServerErrors, zodResolver } from "@/shared/lib/form";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { OptionSelect } from "@/shared/ui/option-select";

import { createStaff, updateStaff, type SavedStaff, type Staff } from "../api";
import { useSaveStaff } from "../queries";
import {
  createSchema,
  nameSchema,
  ownPasswordSchema,
  passwordSchema,
  STAFF_ROLES,
  type CreateValues,
  type NameValues,
  type PasswordValues,
} from "../schema";

type TextField = "name" | "username" | "password";
const BEFORE_ROLE: readonly TextField[] = ["name", "username"];
const AFTER_ROLE: readonly TextField[] = ["password"];
const NAME_ID = "staff-name";
const PASSWORD_ID = "staff-password";

type SaveProps = { onSaved: (saved: SavedStaff) => void; onClose: () => void };

export function StaffCreateDialog({ onSaved, onClose }: SaveProps) {
  const { t } = useTranslation();
  const canGrantAdmin = useCan("access:manage");
  const save = useSaveStaff((values: CreateValues) => createStaff(values));
  const [generalError, setGeneralError] = useState<string | null>(null);
  const form = useForm<CreateValues>({
    resolver: zodResolver(createSchema),
    defaultValues: { username: "", name: "", role: "", password: "" },
  });
  const { errors, isDirty } = form.formState;
  const roles = STAFF_ROLES.filter((role) => !role.perm || canGrantAdmin).map((role) => ({
    value: role.key,
    label: t(`staff.roles.${role.key}`),
  }));

  const submit = form.handleSubmit(async (values) => {
    setGeneralError(null);
    try {
      onSaved(await save.mutateAsync(values));
    } catch (error) {
      if (!applyServerErrors(error, form.setError, ["username", "name", "role", "password"])) {
        setGeneralError(errorMessage(error));
      }
    }
  });

  const textField = (name: TextField) => {
    const id = `staff-${name}`;
    const error = errors[name]?.message;
    const hint = name === "name" ? undefined : t(`staff.hints.${name}`);
    return (
      <FormField id={id} label={t(`staff.fields.${name}`)} hint={hint} error={error}>
        <Input
          id={id}
          {...form.register(name)}
          autoComplete="off"
          aria-required={name !== "password"}
          aria-invalid={Boolean(error)}
          aria-describedby={describedBy(id, { hint, error })}
        />
      </FormField>
    );
  };

  return (
    <FormDialog
      open
      title={t("staff.form.create_title")}
      submitLabel={t("staff.form.submit")}
      dirty={isDirty}
      pending={save.isPending}
      error={generalError}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      {BEFORE_ROLE.map((name) => (
        <Fragment key={name}>{textField(name)}</Fragment>
      ))}
      <Controller
        control={form.control}
        name="role"
        render={({ field }) => (
          <FormField
            id="staff-role"
            label={t("staff.fields.role")}
            hint={t("staff.hints.role")}
            error={errors.role?.message}
          >
            <OptionSelect
              id="staff-role"
              options={roles}
              value={field.value || null}
              onChange={field.onChange}
              placeholder={t("staff.form.role_placeholder")}
              invalid={Boolean(errors.role)}
              className="w-full"
            />
          </FormField>
        )}
      />
      {AFTER_ROLE.map((name) => (
        <Fragment key={name}>{textField(name)}</Fragment>
      ))}
    </FormDialog>
  );
}

export function StaffNameDialog({ staff, onSaved, onClose }: SaveProps & { staff: Staff }) {
  const { t } = useTranslation();
  const save = useSaveStaff((values: NameValues) => updateStaff(staff.id, values));
  const [generalError, setGeneralError] = useState<string | null>(null);
  const form = useForm<NameValues>({
    resolver: zodResolver(nameSchema),
    defaultValues: { name: staff.name ?? "" },
  });
  const { errors, isDirty } = form.formState;
  const error = errors.name?.message;
  const input = form.register("name");
  const submit = form.handleSubmit(async (values) => {
    setGeneralError(null);
    try {
      onSaved(await save.mutateAsync(values));
    } catch (error) {
      if (!applyServerErrors(error, form.setError, ["name"])) setGeneralError(errorMessage(error));
    }
  });
  return (
    <FormDialog
      open
      title={t("staff.form.edit_title", { name: staff.username })}
      description={t("staff.form.edit_description")}
      submitLabel={t("staff.form.submit")}
      dirty={isDirty}
      pending={save.isPending}
      error={generalError}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      <FormField id={NAME_ID} label={t("staff.fields.name")} error={error}>
        <Input
          id={NAME_ID}
          {...input}
          autoComplete="off"
          aria-required
          aria-invalid={Boolean(error)}
          aria-describedby={describedBy(NAME_ID, { error })}
        />
      </FormField>
    </FormDialog>
  );
}

export function StaffPasswordDialog({
  staff,
  isSelf,
  onSaved,
  onClose,
}: SaveProps & { staff: Staff; isSelf: boolean }) {
  const { t } = useTranslation();
  const save = useSaveStaff((values: PasswordValues) => updateStaff(staff.id, values));
  const [generalError, setGeneralError] = useState<string | null>(null);
  const form = useForm<PasswordValues>({
    resolver: zodResolver(isSelf ? ownPasswordSchema : passwordSchema),
    defaultValues: { password: "" },
  });
  const { errors, isDirty } = form.formState;
  const error = errors.password?.message;
  const input = form.register("password");
  const hint = isSelf ? t("staff.hints.own_password") : t("staff.hints.password");
  const submit = form.handleSubmit(async (values) => {
    setGeneralError(null);
    try {
      onSaved(await save.mutateAsync(values));
    } catch (error) {
      if (!applyServerErrors(error, form.setError, ["password"])) {
        setGeneralError(errorMessage(error));
      }
    }
  });
  return (
    <FormDialog
      open
      title={t("staff.password.title", { name: staff.name ?? staff.username })}
      description={t("staff.password.description")}
      submitLabel={t("staff.password.submit")}
      dirty={isDirty}
      pending={save.isPending}
      error={generalError}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      <FormField id={PASSWORD_ID} label={t("staff.password.field")} hint={hint} error={error}>
        <Input
          id={PASSWORD_ID}
          {...input}
          autoComplete="off"
          aria-required={isSelf}
          aria-invalid={Boolean(error)}
          aria-describedby={describedBy(PASSWORD_ID, { hint, error })}
        />
      </FormField>
    </FormDialog>
  );
}

/** Password buatan server: hanya di memori selama dialog terbuka, tidak ditulis ke log. */
export function GeneratedPasswordDialog({
  username,
  password,
  onClose,
}: {
  username: string;
  password: string;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  const copy = () =>
    void navigator.clipboard.writeText(password).then(
      () => setCopied(true),
      () => setCopied(false),
    );
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent role="alertdialog">
        <DialogHeader>
          <DialogTitle>{t("staff.generated.title")}</DialogTitle>
          <DialogDescription>{t("staff.generated.warning")}</DialogDescription>
        </DialogHeader>
        <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-sm">
          <dt className="text-muted-foreground">{t("staff.fields.username")}</dt>
          <dd className="font-mono">{username}</dd>
          <dt className="text-muted-foreground">{t("staff.fields.password")}</dt>
          <dd className="font-mono break-all">{password}</dd>
        </dl>
        <p role="status" className="text-sm text-muted-foreground">
          {copied ? t("staff.generated.copied") : ""}
        </p>
        <DialogFooter>
          <Button variant="outline" onClick={copy}>
            {t("staff.generated.copy")}
          </Button>
          <Button onClick={onClose}>{t("staff.generated.done")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
