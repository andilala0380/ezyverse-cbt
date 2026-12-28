// Editor Markdown untuk soal, opsi, pembahasan, dan wacana (PRD QB-04, QB-05; Q-154 opsi a):
// toolbar format, rumus, dan media. Gambar yang ditempel atau diseret langsung diunggah; penanda
// sementaranya di teks diganti rujukan `media:{id}` setelah selesai, jadi mengetik tidak terhenti.
import {
  type ClipboardEvent,
  type DragEvent,
  type Ref,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { cn } from "@/shared/lib/cn";
import { fieldErrors } from "@/shared/lib/form";
import type { MediaKind } from "@/shared/lib/markdown/media";
import { Button } from "@/shared/ui/button";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Textarea } from "@/shared/ui/textarea";
import { Toolbar, ToolbarButton, ToolbarSeparator } from "@/shared/ui/toolbar";

import { FormulaDialog } from "./FormulaDialog";
import { TOOL_ICONS } from "./icons";
import { ImageDialog } from "./ImageDialog";
import {
  IMAGE_WIDTH_DEFAULT,
  type ImageRef,
  insertText,
  listImages,
  mediaMarkdown,
  prefixLines,
  type Selected,
  wrapSelection,
} from "./markdown-edits";
import type { MediaUploads } from "./use-media-uploads";

/** Batas unggah (PRD QB-06), diperiksa lebih dulu agar berkas besar tidak terkirim percuma. */
const MAX_MEDIA_BYTES = 100 * 1024 * 1024;

const ACCEPT: Record<MediaKind, string> = {
  image: "image/png,image/jpeg,image/gif,image/webp",
  audio: ".mp3,.wav,.m4a,.ogg,.aac,.flac",
  video: ".mp4,.webm,.mov",
};
const MEDIA_KINDS = ["image", "audio", "video"] as const;

const FORMATS = {
  bold: (selected: Selected) => wrapSelection(selected, "**"),
  italic: (selected: Selected) => wrapSelection(selected, "*"),
  heading: (selected: Selected) => prefixLines(selected, () => "### "),
  quote: (selected: Selected) => prefixLines(selected, () => "> "),
  bullets: (selected: Selected) => prefixLines(selected, () => "- "),
  numbers: (selected: Selected) => prefixLines(selected, (index) => `${index + 1}. `),
};
const INLINE_FORMATS = ["bold", "italic"] as const;
const BLOCK_FORMATS = ["heading", "quote", "bullets", "numbers"] as const;

export function MarkdownEditor({
  id,
  label,
  hint,
  error,
  value,
  onChange,
  uploads,
  compact = false,
  required = false,
  inputRef,
}: {
  id: string;
  label: string;
  hint?: string;
  /** Kode validasi. */
  error?: string;
  value: string;
  onChange: (value: string) => void;
  uploads: MediaUploads;
  /** Untuk opsi: tanpa subjudul, kutipan, dan daftar. */
  compact?: boolean;
  required?: boolean;
  inputRef?: Ref<HTMLTextAreaElement>;
}) {
  const { t } = useTranslation();
  const area = useRef<HTMLTextAreaElement>(null);
  const picker = useRef<HTMLInputElement>(null);
  /** Teks terakhir, dibaca saat unggahan selesai jauh setelah render yang memulainya. */
  const latest = useRef(value);
  const pending = useRef<{ start: number; end: number } | null>(null);
  const marks = useRef(0);
  const [formulaOpen, setFormulaOpen] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    latest.current = value;
  }, [value]);
  // Mengganti `value` memindahkan kursor ke akhir; kursor dikembalikan sebelum layar digambar.
  useLayoutEffect(() => {
    if (!pending.current) return;
    area.current?.setSelectionRange(pending.current.start, pending.current.end);
    pending.current = null;
  }, [value]);

  const emit = (next: Selected, keepCursor = true) => {
    if (keepCursor && next.text !== latest.current) {
      pending.current = { start: next.start, end: next.end };
    }
    latest.current = next.text;
    onChange(next.text);
  };
  /** `pending` didahulukan: beberapa berkas disisipkan berturut-turut sebelum layar diperbarui. */
  const selected = (): Selected => ({
    text: latest.current,
    start: pending.current?.start ?? area.current?.selectionStart ?? latest.current.length,
    end: pending.current?.end ?? area.current?.selectionEnd ?? latest.current.length,
  });
  const apply = (edit: (current: Selected) => Selected) => {
    emit(edit(selected()));
    area.current?.focus();
  };

  /** Mengganti penanda unggahan; bila penandanya sudah dihapus pengguna, tidak ada yang disisipkan. */
  const settle = (mark: string, replacement: string) => {
    const { text, start, end } = selected();
    const at = text.indexOf(mark);
    if (at === -1) return;
    const shift = (position: number) =>
      position <= at ? position : Math.max(at, position - mark.length) + replacement.length;
    emit(
      {
        text: text.slice(0, at) + replacement + text.slice(at + mark.length),
        start: shift(start),
        end: shift(end),
      },
      document.activeElement === area.current,
    );
  };

  const addFile = async (file: File) => {
    setFailure(null);
    const name = file.name || t("common.media.image");
    if (file.size > MAX_MEDIA_BYTES) {
      setFailure(
        t("question_bank.editor.upload_failed", {
          name,
          reason: t("common.validation.too_large"),
        }),
      );
      return;
    }
    marks.current += 1;
    const mark = `[${t("question_bank.editor.uploading", { name, number: marks.current })}]`;
    emit(insertText(selected(), file.type.startsWith("image/") ? mark : `\n\n${mark}\n\n`));
    try {
      const media = await uploads.upload(file);
      settle(
        mark,
        media.kind === "image"
          ? mediaMarkdown("image", media.id, t("common.media.image"), IMAGE_WIDTH_DEFAULT)
          : mediaMarkdown(media.kind as MediaKind, media.id, file.name),
      );
    } catch (reason) {
      settle(mark, "");
      const code = fieldErrors(reason).find(({ field }) => field === "file")?.code;
      setFailure(
        t("question_bank.editor.upload_failed", {
          name,
          reason: code
            ? t(`common.validation.${code}`, { defaultValue: errorMessage(reason) })
            : errorMessage(reason),
        }),
      );
    }
  };

  const onPaste = (event: ClipboardEvent) => {
    // Salinan dari Word atau Excel membawa teks beserta gambarnya; yang diinginkan adalah teksnya.
    if (event.clipboardData.getData("text/plain").trim()) return;
    const images = [...event.clipboardData.files].filter((file) => file.type.startsWith("image/"));
    if (!images.length) return;
    event.preventDefault();
    images.forEach((file) => void addFile(file));
  };
  const onDrop = (event: DragEvent) => {
    if (!event.dataTransfer.files.length) return;
    event.preventDefault();
    [...event.dataTransfer.files].forEach((file) => void addFile(file));
  };

  const pick = (kind: MediaKind) => {
    if (!picker.current) return;
    picker.current.accept = ACCEPT[kind];
    picker.current.click();
  };

  const images = listImages(value);
  const image = editing === null ? undefined : images[editing];
  const saveImage = ({ title, width }: Pick<ImageRef, "title" | "width">) => {
    setEditing(null);
    if (!image) return;
    const text = latest.current;
    const markdown = mediaMarkdown("image", image.id, title, width);
    onChange(text.slice(0, image.start) + markdown + text.slice(image.end));
  };
  const formatButton = (name: keyof typeof FORMATS) => (
    <ToolbarButton
      key={name}
      label={t(`question_bank.editor.tools.${name}`)}
      onClick={() => apply(FORMATS[name])}
    >
      {TOOL_ICONS[name]}
    </ToolbarButton>
  );

  return (
    <FormField id={id} label={label} hint={hint} error={error}>
      <div className="flex flex-col">
        <Toolbar
          aria-label={t("question_bank.editor.toolbar", { label })}
          className="rounded-t-lg border border-b-0 border-input bg-muted/40 p-1"
        >
          {INLINE_FORMATS.map(formatButton)}
          {compact ? null : BLOCK_FORMATS.map(formatButton)}
          <ToolbarSeparator />
          <ToolbarButton
            label={t("question_bank.editor.tools.formula")}
            onClick={() => setFormulaOpen(true)}
          >
            {TOOL_ICONS.formula}
          </ToolbarButton>
          {MEDIA_KINDS.map((kind) => (
            <ToolbarButton
              key={kind}
              label={t(`question_bank.editor.tools.${kind}`)}
              onClick={() => pick(kind)}
            >
              {TOOL_ICONS[kind]}
            </ToolbarButton>
          ))}
        </Toolbar>
        <Textarea
          id={id}
          ref={(node) => {
            area.current = node;
            if (typeof inputRef === "function") inputRef(node);
          }}
          className={cn("rounded-t-none", compact ? "min-h-10" : "min-h-32")}
          value={value}
          aria-required={required}
          aria-invalid={Boolean(error)}
          aria-describedby={describedBy(id, { hint, error })}
          onChange={(event) => onChange(event.target.value)}
          onPaste={onPaste}
          onDragOver={(event) => {
            if (event.dataTransfer.types.includes("Files")) event.preventDefault();
          }}
          onDrop={onDrop}
        />
      </div>
      <input
        ref={picker}
        type="file"
        hidden
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (file) void addFile(file);
        }}
      />
      {images.length ? (
        <div
          role="group"
          aria-label={t("question_bank.image.list", { label })}
          className="flex flex-wrap gap-1"
        >
          {images.map((item, index) => (
            <Button key={item.start} variant="outline" size="sm" onClick={() => setEditing(index)}>
              {t("question_bank.image.edit", {
                number: index + 1,
                width: item.width
                  ? t("question_bank.image.pixels", { width: item.width })
                  : t("question_bank.image.full"),
              })}
            </Button>
          ))}
        </div>
      ) : null}
      {failure ? (
        <p role="alert" className="text-xs text-destructive">
          {failure}
        </p>
      ) : null}
      {formulaOpen ? (
        <FormulaDialog
          returnFocus={area}
          onClose={() => setFormulaOpen(false)}
          onInsert={(markdown) => {
            emit(insertText(selected(), markdown));
            setFormulaOpen(false);
          }}
        />
      ) : null}
      {image ? (
        <ImageDialog
          image={image}
          url={uploads.urls[image.id.toLowerCase()]}
          onClose={() => setEditing(null)}
          onSave={saveImage}
        />
      ) : null}
    </FormField>
  );
}
