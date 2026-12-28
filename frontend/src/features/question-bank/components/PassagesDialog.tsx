// Wacana satu paket (PRD QB-05; Q-127, Q-154 opsi a): daftar dengan jumlah media, lalu tulis atau
// baca di dialog yang sama. Tanpa hak ubah, wacana hanya dapat dibaca.
import { useDeferredValue, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { fieldErrors } from "@/shared/lib/form";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";
import { toast } from "@/shared/ui/toast";

import type { Passage } from "../api";
import { MarkdownEditor } from "../editor/MarkdownEditor";
import { useMediaUploads } from "../editor/use-media-uploads";
import { useDeletePassage, usePassages, useSavePassage } from "../queries";

type Mode =
  { view: "list" } | { view: "read"; passage: Passage } | { view: "edit"; passage?: Passage };

const TITLE_ID = "passage-title";
const NO_MEDIA = {};
const STATS = ["image", "audio", "video"] as const;

function PassageForm({
  packageId,
  passage,
  onDirty,
  onSaved,
  onCancel,
}: {
  packageId: string;
  passage: Passage | undefined;
  onDirty: (dirty: boolean) => void;
  onSaved: (passage: Passage) => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const save = useSavePassage(packageId, passage?.id);
  const uploads = useMediaUploads(passage?.media ?? NO_MEDIA);
  const [title, setTitle] = useState(passage?.title ?? "");
  const [content, setContent] = useState(passage?.content ?? "");
  const [submitted, setSubmitted] = useState(false);
  const preview = useDeferredValue(content);

  const server = fieldErrors(save.error);
  const errorOf = (field: "title" | "content", value: string) =>
    submitted && !value.trim() ? "required" : server.find((item) => item.field === field)?.code;
  const titleError = errorOf("title", title);
  const contentError = errorOf("content", content);
  const change = (set: (value: string) => void) => (value: string) => {
    set(value);
    onDirty(true);
  };

  const submit = () => {
    setSubmitted(true);
    if (!title.trim() || !content.trim() || uploads.busy) return;
    save.mutate({ title, content }, { onSuccess: onSaved });
  };

  return (
    <form
      noValidate
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <FormField id={TITLE_ID} label={t("question_bank.passages.name")} error={titleError}>
        <Input
          id={TITLE_ID}
          value={title}
          aria-required
          aria-invalid={Boolean(titleError)}
          aria-describedby={describedBy(TITLE_ID, { error: titleError })}
          onChange={(event) => change(setTitle)(event.target.value)}
        />
      </FormField>
      <MarkdownEditor
        id="passage-content"
        label={t("question_bank.passages.content")}
        required
        error={contentError}
        value={content}
        onChange={change(setContent)}
        uploads={uploads}
      />
      {preview.trim() ? (
        <section
          aria-label={t("question_bank.preview.title")}
          className="rounded-lg border border-border bg-muted/40 p-3"
        >
          <p className="mb-1 text-xs text-muted-foreground">{t("question_bank.preview.title")}</p>
          <MarkdownRenderer media={uploads.urls}>{preview}</MarkdownRenderer>
        </section>
      ) : null}
      {save.error && !server.length ? (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(save.error)}
        </p>
      ) : null}
      <DialogFooter>
        <Button variant="outline" onClick={onCancel}>
          {t("question_bank.passages.back")}
        </Button>
        <Button type="submit" disabled={save.isPending || uploads.busy}>
          {uploads.busy ? t("question_bank.editor.waiting") : t("question_bank.passages.save")}
        </Button>
      </DialogFooter>
    </form>
  );
}

export function PassagesDialog({
  packageId,
  canEdit,
  canRemove,
  startNew = false,
  onSaved,
  onClose,
}: {
  packageId: string;
  canEdit: boolean;
  canRemove: boolean;
  /** Langsung membuka form wacana baru. */
  startNew?: boolean;
  /** Dipanggil setelah wacana dibuat atau diubah. */
  onSaved?: (passage: Passage) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const passages = usePassages(packageId);
  const remove = useDeletePassage(packageId);
  const [mode, setMode] = useState<Mode>({ view: startNew ? "edit" : "list" });
  const [dirty, setDirty] = useState(false);
  const [leaving, setLeaving] = useState<(() => void) | null>(null);
  const [deleting, setDeleting] = useState<Passage | null>(null);

  const toList = () => {
    setDirty(false);
    setMode({ view: "list" });
  };
  /** Menjalankan `action`, setelah konfirmasi bila isian belum disimpan. */
  const leave = (action: () => void) => {
    if (dirty) setLeaving(() => action);
    else action();
  };
  const open = (passage: Passage) => setMode({ view: canEdit ? "edit" : "read", passage });
  const openText = t(canEdit ? "question_bank.actions.edit" : "question_bank.actions.view");
  const deleteText = t("question_bank.actions.delete");
  const create = () => setMode({ view: "edit" });
  const saved = (passage: Passage) => {
    toast.add({
      title: t("question_bank.passages.saved", { name: passage.title }),
      type: "success",
    });
    toList();
    onSaved?.(passage);
  };
  const heading = {
    list: t("question_bank.passages.title"),
    read: mode.view === "read" ? mode.passage.title : "",
    edit:
      mode.view === "edit" && mode.passage
        ? t("question_bank.passages.edit_title")
        : t("question_bank.passages.create_title"),
  }[mode.view];

  return (
    <>
      <Dialog open onOpenChange={(next) => !next && leave(onClose)}>
        <DialogContent className="sm:max-w-3xl">
          <DialogHeader>
            <DialogTitle>{heading}</DialogTitle>
            <DialogDescription>{t("question_bank.passages.description")}</DialogDescription>
          </DialogHeader>

          {mode.view === "edit" ? (
            <PassageForm
              packageId={packageId}
              passage={mode.passage}
              onDirty={setDirty}
              onCancel={() => leave(toList)}
              onSaved={saved}
            />
          ) : null}

          {mode.view === "read" ? (
            <>
              <MarkdownRenderer media={mode.passage.media}>{mode.passage.content}</MarkdownRenderer>
              <DialogFooter>
                <Button variant="outline" onClick={toList}>
                  {t("question_bank.passages.back")}
                </Button>
              </DialogFooter>
            </>
          ) : null}

          {mode.view === "list" ? (
            <>
              {passages.isPending ? (
                <p role="status" className="text-sm text-muted-foreground">
                  {t("common.status.loading")}
                </p>
              ) : null}
              {passages.error ? (
                <div role="alert" className="flex items-center gap-2 text-sm text-destructive">
                  {errorMessage(passages.error)}
                  <Button variant="outline" size="sm" onClick={() => void passages.refetch()}>
                    {t("common.actions.retry")}
                  </Button>
                </div>
              ) : null}
              {passages.data?.length === 0 ? (
                <p className="text-sm text-muted-foreground">{t("question_bank.passages.empty")}</p>
              ) : null}
              <ul className="flex flex-col gap-2">
                {passages.data?.map((passage) => (
                  <li
                    key={passage.id}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-border p-3"
                  >
                    <div className="flex min-w-0 flex-col gap-1">
                      <span className="font-medium break-words text-foreground">
                        {passage.title}
                      </span>
                      <span className="flex flex-wrap gap-1">
                        {STATS.filter((kind) => passage.media_stats[kind] > 0).map((kind) => (
                          <Badge key={kind} variant="outline">
                            {t(`question_bank.passages.stats.${kind}`, {
                              total: passage.media_stats[kind],
                            })}
                          </Badge>
                        ))}
                      </span>
                    </div>
                    <div className="flex gap-1">
                      <Button
                        variant="outline"
                        size="sm"
                        aria-label={`${openText} ${passage.title}`}
                        onClick={() => open(passage)}
                      >
                        {openText}
                      </Button>
                      {canRemove ? (
                        <Button
                          variant="destructive"
                          size="sm"
                          aria-label={`${deleteText} ${passage.title}`}
                          onClick={() => setDeleting(passage)}
                        >
                          {deleteText}
                        </Button>
                      ) : null}
                    </div>
                  </li>
                ))}
              </ul>
              <DialogFooter>
                <Button variant="outline" onClick={onClose}>
                  {t("common.actions.close")}
                </Button>
                {canEdit ? (
                  <Button onClick={create}>{t("question_bank.passages.create")}</Button>
                ) : null}
              </DialogFooter>
            </>
          ) : null}
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={leaving !== null}
        destructive
        title={t("common.discard.title")}
        description={t("common.discard.description")}
        confirmLabel={t("common.discard.confirm")}
        onConfirm={() => {
          leaving?.();
          setLeaving(null);
        }}
        onCancel={() => setLeaving(null)}
      />
      {deleting ? (
        <ConfirmDialog
          open
          destructive
          title={t("question_bank.passages.delete_title", { name: deleting.title })}
          description={t("question_bank.passages.delete_description")}
          confirmLabel={t("question_bank.actions.delete")}
          pending={remove.isPending}
          error={
            remove.error
              ? fieldErrors(remove.error).some(({ code }) => code === "in_use")
                ? t("question_bank.passages.in_use")
                : errorMessage(remove.error)
              : null
          }
          onConfirm={() => remove.mutate(deleting.id, { onSuccess: () => setDeleting(null) })}
          onCancel={() => {
            remove.reset();
            setDeleting(null);
          }}
        />
      ) : null}
    </>
  );
}
