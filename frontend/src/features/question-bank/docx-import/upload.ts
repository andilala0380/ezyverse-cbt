// Gambar dari berkas Word diunggah sebelum soalnya dikirim, sehingga soal tidak pernah tersimpan
// dengan gambar yang hilang.
import type { DocxImage } from "./index";

/** Unggahan bersamaan; cukup untuk koneksi sekolah tanpa memenuhi antrean browser. */
const PARALLEL = 3;

export class ImageUploadError extends Error {
  constructor(
    /** Soal pertama yang memakai gambar ini. */
    readonly number: number,
    override readonly cause: unknown,
  ) {
    super("image_upload_failed");
  }
}

/**
 * Mengunggah gambar yang belum ada di `ids` (kunci gambar → ID media) dan melengkapinya, sehingga
 * percobaan ulang melanjutkan dari gambar yang gagal. Berhenti bila `signal` dibatalkan.
 */
export async function uploadImages(
  images: ReadonlyMap<string, DocxImage>,
  ids: Map<string, string>,
  upload: (file: File) => Promise<{ id: string }>,
  { signal, onProgress }: { signal: AbortSignal; onProgress: (done: number) => void },
): Promise<void> {
  const waiting = [...images].filter(([path]) => !ids.has(path));
  let failure: ImageUploadError | null = null;
  const worker = async () => {
    for (let next = waiting.shift(); next && !failure; next = waiting.shift()) {
      if (signal.aborted) return;
      const [path, { file, number }] = next;
      try {
        ids.set(path, (await upload(file)).id);
        onProgress(ids.size);
      } catch (error) {
        failure ??= new ImageUploadError(number, error);
      }
    }
  };
  onProgress(ids.size);
  await Promise.all(Array.from({ length: PARALLEL }, worker));
  if (failure) throw failure as ImageUploadError;
}
