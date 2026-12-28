// `MarkdownRenderer` (FE §16; PRD QB-04, QB-05): Markdown, rumus KaTeX, gambar berlebar, audio, dan
// video. Isinya dimuat sebagai chunk terpisah agar JS awal `/exam` tetap di bawah anggaran (FE §4).
import { Component, lazy, type ReactNode, Suspense } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";
import type { MediaUrls } from "@/shared/lib/markdown/media";

import { Skeleton } from "./skeleton";

const MarkdownContent = lazy(() => import("@/shared/lib/markdown/markdown-content"));

const NO_MEDIA: MediaUrls = {};

/** Chunk gagal dimuat: teks aslinya tetap dapat dibaca. */
class LoadBoundary extends Component<{ fallback: ReactNode; children: ReactNode }> {
  override state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  override render() {
    return this.state.failed ? this.props.fallback : this.props.children;
  }
}

function LoadFailed({ children }: { children: string }) {
  const { t } = useTranslation();
  return (
    <>
      <span className="block whitespace-pre-wrap">{children}</span>
      <span className="mt-2 block text-sm">{t("common.media.format_failed")}</span>
    </>
  );
}

export function MarkdownRenderer({
  children,
  media = NO_MEDIA,
  className,
}: {
  children: string;
  /** Peta `media` dari respons server. Media di luar peta ini tidak pernah dimuat. */
  media?: MediaUrls;
  className?: string;
}) {
  return (
    <div data-slot="markdown" className={cn("prose prose-content max-w-none", className)}>
      <LoadBoundary fallback={<LoadFailed>{children}</LoadFailed>}>
        <Suspense fallback={<Skeleton aria-hidden="true" className="h-6 w-2/3" />}>
          <MarkdownContent media={media}>{children}</MarkdownContent>
        </Suspense>
      </LoadBoundary>
    </div>
  );
}
