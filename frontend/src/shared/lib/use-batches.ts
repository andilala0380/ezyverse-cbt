// Aksi massal server dalam potongan berurutan (PRD 9; Q-170). Setelah terhenti, `resume`
// melanjutkan dari potongan yang gagal dengan kunci yang sama, sehingga tidak ada yang diproses dua
// kali.
import { useMutation } from "@tanstack/react-query";
import { useRef, useState } from "react";

import { batches, type Batch } from "@/shared/lib/bulk";

export function useBatches<R>(
  send: (batch: Batch) => Promise<R>,
  /** Hasil potongan yang sudah selesai; juga dipanggil bila terhenti di tengah. */
  onSettled: (results: readonly R[]) => void,
) {
  const queue = useRef<Batch[]>([]);
  const results = useRef<R[]>([]);
  const [progress, setProgress] = useState({ done: 0, total: 0 });
  const mutation = useMutation({
    mutationFn: async () => {
      for (let batch = queue.current[0]; batch; batch = queue.current[0]) {
        results.current = [...results.current, await send(batch)];
        queue.current.shift();
        const sent = batch.ids.length;
        setProgress(({ done, total }) => ({ done: done + sent, total }));
      }
      return results.current;
    },
    onSettled: () => onSettled(results.current),
  });
  return {
    /** Hasil tiap potongan setelah semuanya selesai. */
    results: mutation.data,
    error: mutation.error,
    started: !mutation.isIdle,
    pending: mutation.isPending,
    progress,
    start: (ids: readonly string[]) => {
      queue.current = batches(ids);
      results.current = [];
      setProgress({ done: 0, total: ids.length });
      mutation.mutate();
    },
    resume: () => mutation.mutate(),
  };
}
