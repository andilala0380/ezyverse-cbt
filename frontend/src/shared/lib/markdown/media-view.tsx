// Gambar berlebar, pemutar audio, dan pemutar video di konten soal. Elemen luar memakai `span`
// karena Markdown menaruh media di dalam `<p>`.
import { createContext, use, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { AlertIcon } from "@/shared/ui/icons";

import { type MediaKind, type MediaUrls, parseMediaLabel, resolveMedia } from "./media";

export const MediaUrlsContext = createContext<MediaUrls>({});

function Unavailable({
  kind,
  title,
  onRetry,
}: {
  kind: MediaKind;
  title: string;
  onRetry?: () => void;
}) {
  const { t } = useTranslation();
  return (
    <span className="not-prose my-3 flex flex-wrap items-center gap-3 rounded-lg border border-dashed border-border bg-muted p-3 text-sm text-foreground">
      <AlertIcon className="size-5 shrink-0" aria-hidden="true" />
      <span className="min-w-0 flex-1">
        <span className="block font-medium">{t(`common.media.unavailable.${kind}`)}</span>
        {title && <span className="block break-words">{title}</span>}
        {onRetry && <span className="block">{t("common.media.check_connection")}</span>}
      </span>
      {onRetry && (
        <Button variant="outline" onClick={onRetry}>
          {t("common.media.retry")}
        </Button>
      )}
    </span>
  );
}

/** Alamat yang gagal dimuat; dicoba lagi saat koneksi pulih. */
function useFailedUrl() {
  const [failed, setFailed] = useState<string | null>(null);
  useEffect(() => {
    if (failed === null) return;
    const retry = () => setFailed(null);
    window.addEventListener("online", retry);
    return () => window.removeEventListener("online", retry);
  }, [failed]);
  return [failed, setFailed] as const;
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

function Picture({ title, url, width }: { title: string; url: string; width?: number }) {
  const { t } = useTranslation();
  const [failed, setFailed] = useFailedUrl();
  // Gambar yang sudah tampil tidak dimuat ulang saat alamatnya berganti ke salinan di perangkat.
  const [shown, setShown] = useState<string | null>(null);
  if (failed === url && !shown) return <Unavailable kind="image" title={title} />;
  const src = shown ?? url;
  return (
    <img
      src={src}
      alt={title || t("common.media.image")}
      onLoad={() => setShown(src)}
      onError={() => setFailed(src)}
      className="not-prose my-2 block h-auto max-w-full rounded-lg"
      style={{ width: width ?? "100%" }}
    />
  );
}

function PlayerOrRetry(props: Omit<PlayerProps, "onError">) {
  const [failed, setFailed] = useFailedUrl();
  if (failed === props.url) {
    return <Unavailable {...props} onRetry={() => setFailed(null)} />;
  }
  return <Player {...props} onError={() => setFailed(props.url)} />;
}

/** Media `![alt](media:{id})`. `key` mengganti elemen saat medianya berganti (PRD STU-09). */
export function MediaView({ src, alt }: { src?: string; alt?: string }) {
  const url = resolveMedia(src, use(MediaUrlsContext));
  const { kind, title, width } = parseMediaLabel(alt);
  if (!url) return <Unavailable kind={kind} title={title} />;
  return kind === "image" ? (
    <Picture key={src} title={title} url={url} width={width} />
  ) : (
    <PlayerOrRetry key={src} kind={kind} title={title} url={url} width={width} />
  );
}
