// Pekerjaan terakhir sebelum sesi yang diakhiri server ditutup (PRD STU-06; FE §8): halaman ujian
// mengirim jawaban yang tertunda. Server menerimanya beberapa detik sesudah pencabutan (ADR-0016).
type Task = () => Promise<unknown>;

const LIMIT_MS = 3_000;
const tasks = new Set<Task>();

/** Mendaftarkan pekerjaan; hasilnya fungsi untuk melepasnya. */
export function onSessionEnding(task: Task): () => void {
  tasks.add(task);
  return () => tasks.delete(task);
}

/** Menjalankan semua pekerjaan, paling lama 3 detik; tidak pernah gagal. */
export async function finishSessionTasks(): Promise<void> {
  if (tasks.size === 0) return;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const limit = new Promise((resolve) => {
    timer = setTimeout(resolve, LIMIT_MS);
  });
  await Promise.race([Promise.allSettled([...tasks].map((task) => task())), limit]);
  clearTimeout(timer);
}
