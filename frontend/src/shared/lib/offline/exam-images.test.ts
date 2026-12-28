import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { dropExamImages, keepExamImages } from "./exam-images";

/** Cache API secukupnya: jsdom tidak memilikinya. */
class FakeCaches {
  stores = new Map<string, Map<string, Response>>();
  full = false;
  keys = async () => [...this.stores.keys()];
  delete = async (name: string) => this.stores.delete(name);
  open = async (name: string) => {
    const store = this.stores.get(name) ?? new Map<string, Response>();
    this.stores.set(name, store);
    const path = (url: string) => url.split("?")[0] ?? "";
    return {
      match: async (url: string, options?: CacheQueryOptions) =>
        options?.ignoreSearch
          ? [...store].find(([saved]) => path(saved) === path(url))?.[1].clone()
          : store.get(url)?.clone(),
      put: async (url: string, response: Response) => {
        if (this.full) throw new DOMException("penuh", "QuotaExceededError");
        store.set(url, response);
      },
    };
  };
}

const A = ["a", "/api/v1/media/a?exp=1&sig=x"] as const;
const B = ["b", "/api/v1/media/b?exp=1&sig=x"] as const;
let store: FakeCaches;
let ready: string[];
let stop: () => void = () => undefined;
const request = vi.fn<typeof fetch>();
const keep = (images: (readonly [string, string])[] = [A], participant = "p1") => {
  stop = keepExamImages(participant, images, (id) => ready.push(id));
};
const advance = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
const image = async () => new Response("gambar");

beforeEach(() => {
  vi.useFakeTimers();
  store = new FakeCaches();
  ready = [];
  vi.stubGlobal("caches", store);
  vi.stubGlobal("fetch", request.mockReset().mockImplementation(image));
  URL.createObjectURL = vi.fn(() => "blob:x");
  URL.revokeObjectURL = vi.fn();
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe("gambar soal di perangkat (STU-07; FE §11.4; Q-153 a)", () => {
  it("diunduh sekali; tanda tangan baru memakai salinan yang sama", async () => {
    keep([A, B]);
    await advance();
    expect(ready.sort()).toEqual(["a", "b"]);
    expect([...store.stores.keys()]).toEqual(["ezcbt-media-p1"]);
    stop();
    expect(URL.revokeObjectURL).toHaveBeenCalledTimes(2);

    keep([["a", "/api/v1/media/a?exp=2&sig=y"]]);
    await advance();
    expect(ready).toHaveLength(3);
    expect(request).toHaveBeenCalledTimes(2);
  });

  it("paling banyak 3 unduhan sekaligus", async () => {
    request.mockImplementation(() => new Promise(() => undefined));
    keep(["1", "2", "3", "4", "5"].map((id) => [id, `/api/v1/media/${id}`] as const));
    await advance();
    expect(request).toHaveBeenCalledTimes(3);
  });

  it("gagal: diulang tiap 10 detik dan saat koneksi pulih", async () => {
    request.mockRejectedValueOnce(new TypeError("offline"));
    request.mockResolvedValueOnce(new Response(null, { status: 503 }));
    keep();
    await advance();
    await advance(10_000);
    expect(request).toHaveBeenCalledTimes(2);
    expect(ready).toEqual([]);
    window.dispatchEvent(new Event("online"));
    await advance();
    expect(ready).toEqual(["a"]);
    await advance(60_000);
    expect(request).toHaveBeenCalledTimes(3);
  });

  it("ditolak server: tidak diulang dan tidak disimpan", async () => {
    request.mockResolvedValue(new Response(null, { status: 404 }));
    keep();
    await advance(60_000);
    expect(request).toHaveBeenCalledTimes(1);
    expect(store.stores.get("ezcbt-media-p1")?.size).toBe(0);
  });

  it("penyimpanan penuh, tidak ada, atau tidak menjawab: tetap dipakai dari memori", async () => {
    store.full = true;
    keep();
    await advance();
    stop();
    vi.stubGlobal("caches", undefined);
    keep();
    await advance();
    stop();
    expect(ready).toEqual(["a", "a"]);
    vi.stubGlobal("caches", { keys: () => new Promise(() => undefined), open: store.open });
    keep();
    await advance(3_000);
    expect(ready).toHaveLength(3);
  });

  it("membuka ujian menghapus gambar peserta lain; `dropExamImages` menghapus semuanya", async () => {
    await store.open("ezcbt-media-lama");
    await store.open("ezcbt-assets");
    keep();
    await advance();
    expect([...store.stores.keys()].sort()).toEqual(["ezcbt-assets", "ezcbt-media-p1"]);
    await dropExamImages();
    expect([...store.stores.keys()]).toEqual(["ezcbt-assets"]);
  });

  it("dihentikan di tengah unduhan: tidak ada pengulangan", async () => {
    request.mockRejectedValue(new TypeError("offline"));
    keep();
    await advance();
    stop();
    window.dispatchEvent(new Event("online"));
    await advance(60_000);
    expect(request).toHaveBeenCalledTimes(1);
  });
});
