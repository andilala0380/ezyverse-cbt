// Unggahan media satu form (PRD QB-04, QB-06): URL media dari server ditambah yang baru diunggah,
// dan jumlah unggahan yang masih berjalan agar form tidak disimpan sebelum selesai.
import { useState } from "react";

import type { MediaUrls } from "@/shared/lib/markdown/media";

import { type Media, uploadMedia } from "../api";

export interface MediaUploads {
  urls: MediaUrls;
  busy: boolean;
  upload: (file: File) => Promise<Media>;
}

export function useMediaUploads(initial: MediaUrls): MediaUploads {
  const [added, setAdded] = useState<MediaUrls>({});
  const [running, setRunning] = useState(0);
  return {
    urls: { ...initial, ...added },
    busy: running > 0,
    upload: async (file) => {
      setRunning((total) => total + 1);
      try {
        const media = await uploadMedia(file);
        setAdded((current) => ({ ...current, [media.id]: media.url }));
        return media;
      } finally {
        setRunning((total) => total - 1);
      }
    },
  };
}
