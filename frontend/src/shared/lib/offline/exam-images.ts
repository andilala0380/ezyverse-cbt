// Gambar soal untuk offline (PRD STU-07; FE §11.4; Q-153 a): diunduh ke Cache API
// `ezcbt-media-<participantId>`, lalu diberikan sebagai alamat `blob:`. Bila Cache API tidak tersedia
// atau penuh, gambar tetap tersimpan di memori selama halaman terbuka.
import { inTime } from "./in-time";

const PREFIX = "ezcbt-media-";
/** Dibatasi agar unduhan tidak menghambat pengiriman jawaban. */
const PARALLEL = 3;
/** Sama dengan pengiriman ulang jawaban (STU-06). */
const RETRY_MS = 10_000;

const ignore = () => undefined;

/** Menghapus gambar di perangkat ini, kecuali milik peserta `keep`. */
export async function dropExamImages(keep?: string): Promise<void> {
  try {
    const names = await inTime(caches.keys());
    const old = names.filter((name) => name.startsWith(PREFIX) && name !== PREFIX + keep);
    await inTime(Promise.all(old.map((name) => caches.delete(name))));
  } catch {
    // Cache API tidak tersedia (bukan HTTPS, diblokir kebijakan), jadi tidak ada yang tersimpan.
  }
}

/**
 * Mengunduh `images` (ID → URL bertanda tangan) dan memanggil `onReady` untuk setiap gambar yang siap.
 * Yang gagal diulang tiap 10 detik dan saat koneksi pulih. Hasilnya fungsi untuk berhenti.
 */
export function keepExamImages(
  participant: string,
  images: ReadonlyArray<readonly [id: string, url: string]>,
  onReady: (id: string, blobUrl: string) => void,
): () => void {
  const stopping = new AbortController();
  const { signal } = stopping;
  const blobUrls: string[] = [];
  let waiting = [...images];
  let running = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const store = dropExamImages(participant)
    .then(() => inTime(caches.open(PREFIX + participant)))
    .catch(() => null);

  /** `null` bila server menolak, sehingga mengulang tidak ada gunanya. */
  async function load(url: string): Promise<Blob | null> {
    const cache = await store;
    // Tanda tangan di query berganti setiap paper diambil; isinya tetap untuk ID yang sama.
    const saved = await inTime(cache?.match(url, { ignoreSearch: true }) ?? noMatch()).catch(
      ignore,
    );
    if (saved) return saved.blob();
    const response = await fetch(url, { signal });
    if (response.status >= 500) throw new Error(`media ${response.status}`);
    if (!response.ok) return null;
    const copy = response.clone();
    const blob = await response.blob();
    if (cache) await inTime(cache.put(url, copy)).catch(ignore);
    return blob;
  }

  async function run(): Promise<void> {
    if (running || signal.aborted) return;
    running = true;
    clearTimeout(timer);
    const queue = waiting;
    waiting = [];
    const worker = async () => {
      for (let next = queue.shift(); next && !signal.aborted; next = queue.shift()) {
        const [id, url] = next;
        try {
          const blob = await load(url);
          if (!blob || signal.aborted) continue;
          const blobUrl = URL.createObjectURL(blob);
          blobUrls.push(blobUrl);
          onReady(id, blobUrl);
        } catch {
          waiting.push(next);
        }
      }
    };
    await Promise.all(Array.from({ length: PARALLEL }, worker));
    running = false;
    if (waiting.length > 0 && !signal.aborted) timer = setTimeout(() => void run(), RETRY_MS);
  }

  const onOnline = () => void run();
  window.addEventListener("online", onOnline);
  void run();
  return () => {
    stopping.abort();
    clearTimeout(timer);
    window.removeEventListener("online", onOnline);
    for (const blobUrl of blobUrls) URL.revokeObjectURL(blobUrl);
  };
}

const noMatch = (): Promise<undefined> => Promise.resolve(undefined);
