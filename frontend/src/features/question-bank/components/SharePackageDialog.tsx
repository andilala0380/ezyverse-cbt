// Berbagi paket ke guru lain (PRD QB-15; ADR-0020). Penerima yang akunnya tidak lagi memenuhi syarat
// ditampilkan tanpa nama dan dilepas saat disimpan, karena server menolak daftar yang memuatnya.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { fieldErrors } from "@/shared/lib/form";
import { Button } from "@/shared/ui/button";
import { FormDialog } from "@/shared/ui/form-dialog";
import { FormField } from "@/shared/ui/form-field";
import { OptionSelect } from "@/shared/ui/option-select";
import { SearchableSelect } from "@/shared/ui/searchable-select";
import { toast } from "@/shared/ui/toast";

import type { QuestionPackage, ShareRecipient } from "../api";
import { useSetShares, useSharing } from "../queries";

const VIEW = "view";
const COPY = "copy";
const ADD_ID = "share-add";
const focusAdd = () => document.getElementById(ADD_ID)?.focus();

/** Server menolak salah satu penerima: akunnya dinonaktifkan selama dialog terbuka. */
const isRefused = (error: unknown) =>
  fieldErrors(error).some(({ field }) => field.startsWith("shares["));

const labelOf = ({ name, username }: ShareRecipient) => (name ? `${name} (${username})` : username);

export function SharePackageDialog({
  pkg,
  onClose,
}: {
  pkg: QuestionPackage;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const sharing = useSharing(pkg.id);
  const save = useSetShares(pkg.id);
  // Mode per penerima setelah diubah di dialog; `null` = belum ada perubahan.
  const [changed, setChanged] = useState<ReadonlyMap<string, string> | null>(null);
  const [added, setAdded] = useState(0);

  // Kotak pilih dipasang ulang setelah dipakai; fokusnya dikembalikan agar guru berikutnya dapat
  // langsung dicari.
  useEffect(() => {
    if (added > 0) focusAdd();
  }, [added]);

  const recipients = sharing.data?.recipients ?? [];
  const modes =
    changed ?? new Map(sharing.data?.shares.map(({ user_id, mode }) => [user_id, mode]));
  const active = recipients.filter(({ user_id }) => modes.has(user_id));
  const inactive = [...modes.keys()].filter((id) => active.every(({ user_id }) => user_id !== id));

  const setMode = (id: string, mode: string) => setChanged(new Map(modes).set(id, mode));
  const remove = (id: string) => {
    const next = new Map(modes);
    next.delete(id);
    setChanged(next);
    focusAdd();
  };
  const add = (id: string | null) => {
    if (!id) return;
    setMode(id, VIEW);
    setAdded((count) => count + 1);
  };

  const submit = () =>
    save.mutate(
      active.map(({ user_id }) => ({ user_id, mode: modes.get(user_id) ?? VIEW })),
      {
        onSuccess: () => {
          toast.add({ title: t("question_bank.share.saved"), type: "success" });
          onClose();
        },
        // Pilihan yang sudah dibuat tetap; hanya daftar gurunya yang diperbarui.
        onError: (error) => {
          if (isRefused(error)) void sharing.refetch();
        },
      },
    );
  const error = sharing.error ?? save.error;

  return (
    <FormDialog
      open
      title={t("question_bank.share.dialog_title", { name: pkg.name })}
      description={t("question_bank.share.description")}
      submitLabel={t("question_bank.share.save")}
      submitDisabled={!sharing.data}
      dirty={changed !== null}
      pending={save.isPending}
      error={
        isRefused(error) ? t("question_bank.share.refused") : error ? errorMessage(error) : null
      }
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
      onClose={onClose}
    >
      {sharing.data ? (
        <>
          <FormField id={ADD_ID} label={t("question_bank.share.add")}>
            <SearchableSelect
              // Kotak dikosongkan setelah guru ditambahkan.
              key={added}
              id={ADD_ID}
              value={null}
              onChange={add}
              options={recipients
                .filter(({ user_id }) => !modes.has(user_id))
                .map((item) => ({ value: item.user_id, label: labelOf(item) }))}
              placeholder={t("question_bank.share.placeholder")}
              emptyText={t("question_bank.share.no_match")}
            />
          </FormField>
          {modes.size === 0 ? (
            <p className="text-sm text-muted-foreground">{t("question_bank.share.empty")}</p>
          ) : (
            <ul
              aria-label={t("question_bank.share.list")}
              className="flex max-h-64 flex-col divide-y divide-border overflow-y-auto"
            >
              {active.map((item) => (
                <li key={item.user_id} className="flex flex-wrap items-center gap-2 py-2">
                  <span className="min-w-0 flex-1 basis-full text-sm break-words sm:basis-0">
                    {labelOf(item)}
                  </span>
                  <OptionSelect
                    label={t("question_bank.share.mode_for", { name: labelOf(item) })}
                    value={modes.get(item.user_id) ?? VIEW}
                    onChange={(mode) => setMode(item.user_id, mode)}
                    options={[
                      { value: VIEW, label: t("question_bank.share.view") },
                      { value: COPY, label: t("question_bank.share.copy") },
                    ]}
                  />
                  <Button
                    variant="ghost"
                    size="sm"
                    aria-label={t("question_bank.share.remove_name", { name: labelOf(item) })}
                    onClick={() => remove(item.user_id)}
                  >
                    {t("question_bank.share.remove")}
                  </Button>
                </li>
              ))}
              {inactive.map((id) => (
                <li key={id} className="py-2 text-sm text-muted-foreground">
                  {t("question_bank.share.inactive")}
                </li>
              ))}
            </ul>
          )}
        </>
      ) : sharing.isPending ? (
        <p role="status" className="text-sm text-muted-foreground">
          {t("common.status.loading")}
        </p>
      ) : null}
    </FormDialog>
  );
}
