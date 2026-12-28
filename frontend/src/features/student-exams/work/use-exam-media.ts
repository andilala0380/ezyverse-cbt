// URL media halaman pengerjaan: gambar yang sudah diunduh memakai salinan di perangkat (PRD STU-07; FE
// §11.4). Audio dan video selalu dari server (Q-153 a).
import { useEffect, useMemo, useState } from "react";

import { imageIds, type MediaUrls } from "@/shared/lib/markdown/media";
import { keepExamImages } from "@/shared/lib/offline";

import type { Paper } from "../api";

/** Seluruh teks Markdown di paper, menurut urutan soal peserta. */
export function paperContents({ questions, passages }: Paper): string[] {
  return questions.flatMap((question) => [
    passages.find(({ id }) => id === question.passage_id)?.content ?? "",
    question.content,
    ...[
      ...question.options,
      ...question.statements,
      ...(question.matching?.left ?? []),
      ...(question.matching?.right ?? []),
    ].map(({ content }) => content),
  ]);
}

export function useExamMedia(paper: Paper): MediaUrls {
  const [saved, setSaved] = useState<MediaUrls>({});
  useEffect(() => {
    const images = imageIds(paperContents(paper)).flatMap((id) => {
      const url = paper.media[id];
      return url ? [[id, url] as const] : [];
    });
    const stop = keepExamImages(paper.participant_id, images, (id, blobUrl) =>
      setSaved((current) => ({ ...current, [id]: blobUrl })),
    );
    return () => {
      stop();
      setSaved({});
    };
  }, [paper]);
  return useMemo(() => ({ ...paper.media, ...saved }), [paper.media, saved]);
}
