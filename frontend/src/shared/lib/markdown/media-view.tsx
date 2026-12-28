// Gambar berlebar, pemutar audio, dan pemutar video di konten soal. Elemen luar memakai `span`
// karena Markdown menaruh media di dalam `<p>`.
import { createContext, use, useState } from "react";
import { useTranslation } from "react-i18next";

import { AlertIcon } from "@/shared/ui/icons";

import { type MediaKind, type MediaUrls, parseMediaLabel, resolveMedia } from "./media";

export const MediaUrlsContext = createContext<MediaUrls>({});

function Unavailable({ kind, title }: { kind: MediaKind; title: string }) {
  const { t } = useTranslation();
  return (
    <span className="not-prose my-3 flex items-center gap-3 rounded-lg border border-dashed border-border bg-muted p-3 text-sm text-foreground">
      <AlertIcon className="size-5 shrink-0" aria-hidden="true" />
      <span className="min-w-0">
        <span className="block font-medium">{t(`common.media.unavailable.${kind}`)}</span>
        {title && <span className="block break-words">{title}</span>}
      </span>
    </span>
  );
}

function Player({ kind, title, url, width, onError }: PlayerProps) {
  const { t } = useTranslation();
  const label = title || t(`common.media.${kind}`);
  const shared = { src: url, controls: true, preload: "metadata", "aria-label": label, onError };
  return (
    <span
      className="not-prose my-4 block max-w-full overflow-hidden rounded-lg border border-border bg-muted text-foreground"
      style={{ width: kind === "video" && width ? width : undefined }}
    >
      <span aria-hidden="true" className="block px-3 py-2 text-sm font-medium break-words">
        {label}
      </span>
      {kind === "audio" ? (
        <audio {...shared} className="block h-11 w-full px-2 pb-2" />
      ) : (
        <video {...shared} playsInline className="block h-auto max-h-120 w-full bg-black" />
      )}
    </span>
  );
}

interface PlayerProps {
  kind: "audio" | "video";
  title: string;
  url: string;
  width?: number;
  onError: () => void;
}

function LoadedMedia({ url, alt }: { url: string; alt?: string }) {
  const { t } = useTranslation();
  const [failed, setFailed] = useState(false);
  const { kind, title, width } = parseMediaLabel(alt);
  const onError = () => setFailed(true);
  if (failed) return <Unavailable kind={kind} title={title} />;
  if (kind !== "image") return <Player {...{ kind, title, url, width, onError }} />;
  return (
    <img
      src={url}
      alt={title || t("common.media.image")}
      onError={onError}
      className="not-prose my-2 block h-auto max-w-full rounded-lg"
      style={{ width: width ?? "100%" }}
    />
  );
}

/** Media `![alt](media:{id})`. `key` mengganti elemen saat medianya berganti (PRD STU-09). */
export function MediaView({ src, alt }: { src?: string; alt?: string }) {
  const url = resolveMedia(src, use(MediaUrlsContext));
  if (!url) {
    const { kind, title } = parseMediaLabel(alt);
    return <Unavailable kind={kind} title={title} />;
  }
  return <LoadedMedia key={url} url={url} alt={alt} />;
}
