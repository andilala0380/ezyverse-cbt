// Keterangan dan lebar satu gambar di teks (PRD QB-05): pilihan v1.6 atau angka bebas.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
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

import {
  IMAGE_WIDTH_MAX,
  IMAGE_WIDTH_MIN,
  IMAGE_WIDTH_PRESETS,
  type ImageRef,
} from "./markdown-edits";

const TITLE_ID = "image-title";
const WIDTH_ID = "image-width";
const NUMERIC = "numeric";

/** Kosong = penuh; `null` bila di luar rentang atau bukan bilangan bulat. */
function parseWidth(value: string): { width: number | null } | null {
  const text = value.trim();
  if (!text) return { width: null };
  const width = /^\d+$/.test(text) ? Number(text) : NaN;
  return width >= IMAGE_WIDTH_MIN && width <= IMAGE_WIDTH_MAX ? { width } : null;
}

export function ImageDialog({
  image,
  url,
  onSave,
  onClose,
}: {
  image: ImageRef;
  url: string | undefined;
  onSave: (change: { title: string; width: number | null }) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [title, setTitle] = useState(image.title);
  const [width, setWidth] = useState(image.width === null ? "" : String(image.width));
  const [submitted, setSubmitted] = useState(false);
  const parsed = parseWidth(width);
  const error = submitted && !parsed ? "image_width" : undefined;

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("question_bank.image.title")}</DialogTitle>
          <DialogDescription>{t("question_bank.image.description")}</DialogDescription>
        </DialogHeader>
        {url ? (
          <div className="max-h-60 overflow-auto rounded-lg border border-border bg-muted/40 p-2">
            <img
              src={url}
              alt={title}
              className="h-auto max-w-full"
              style={{ width: parsed?.width ?? "100%" }}
            />
          </div>
        ) : null}
        <FormField
          id={TITLE_ID}
          label={t("question_bank.image.alt")}
          hint={t("question_bank.image.alt_hint")}
        >
          <Input
            id={TITLE_ID}
            value={title}
            aria-describedby={describedBy(TITLE_ID, { hint: true })}
            onChange={(event) => setTitle(event.target.value)}
          />
        </FormField>
        <FormField
          id={WIDTH_ID}
          label={t("question_bank.image.width")}
          hint={t("question_bank.image.width_hint", { min: IMAGE_WIDTH_MIN, max: IMAGE_WIDTH_MAX })}
          error={error}
        >
          <div role="group" aria-label={t("question_bank.image.presets")} className="flex gap-1">
            {IMAGE_WIDTH_PRESETS.map((preset) => (
              <Button
                key={preset}
                variant="outline"
                size="sm"
                aria-pressed={parsed?.width === preset}
                onClick={() => setWidth(String(preset))}
              >
                {t("question_bank.image.pixels", { width: preset })}
              </Button>
            ))}
            <Button
              variant="outline"
              size="sm"
              aria-pressed={width.trim() === ""}
              onClick={() => setWidth("")}
            >
              {t("question_bank.image.full")}
            </Button>
          </div>
          <Input
            id={WIDTH_ID}
            inputMode={NUMERIC}
            value={width}
            aria-invalid={Boolean(error)}
            aria-describedby={describedBy(WIDTH_ID, { hint: true, error })}
            onChange={(event) => setWidth(event.target.value)}
          />
        </FormField>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {t("common.actions.cancel")}
          </Button>
          <Button
            onClick={() => {
              setSubmitted(true);
              if (parsed) onSave({ title, width: parsed.width });
            }}
          >
            {t("question_bank.image.save")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
