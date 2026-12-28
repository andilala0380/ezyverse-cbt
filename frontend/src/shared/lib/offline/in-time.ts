/** Penyimpanan perangkat yang belum menjawab selama ini dianggap tidak tersedia (ADR-0017). */
export const WAIT_MS = 3_000;

/** Gagal bila `work` belum selesai setelah `WAIT_MS`. */
export async function inTime<T>(work: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error("penyimpanan perangkat tidak menjawab")), WAIT_MS);
  });
  try {
    return await Promise.race([work, late]);
  } finally {
    clearTimeout(timer);
  }
}
