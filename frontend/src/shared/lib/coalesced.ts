/**
 * `run` paling sering sekali per `gap` dan tidak pernah tumpang tindih. Permintaan yang datang saat
 * `run` berjalan memicu satu `run` lagi sesudahnya, sehingga perubahan terakhir tidak terlewat.
 */
export function coalesced(run: () => Promise<unknown>, gap: number): () => void {
  let busy = false;
  let wanted = false;
  const start = () => {
    wanted = busy;
    if (busy) return;
    busy = true;
    const rest = new Promise((resolve) => setTimeout(resolve, gap));
    void Promise.allSettled([run(), rest]).then(() => {
      busy = false;
      if (wanted) start();
    });
  };
  return start;
}
