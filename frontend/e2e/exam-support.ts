// Bantuan E2E ujian siswa: ujian dibuat lewat API sebagai `e2e-admin` dari data `dev/e2e/exam.sql`.
import { expect, type APIRequestContext, type Page } from "@playwright/test";

import { ADMIN, devPassword, login, SISWA } from "./support";

const id = (tail: string) => `0193a000-0000-7000-8000-000000e2e${tail}`;
export const TOTAL = 10;
/** Nama `e2e-siswa` di daftar peserta. */
export const SISWA_NAME = "Siswa E2E";

/** Kelas `e2e-siswa`, dan kelas `e2e-siswa-b` yang sendirian. */
export const KELAS = id("051");
export const KELAS_B = id("058");
export const SISWA_B_NAME = "Siswa Perangkat";

export type Exam = { id: string; title: string; token: string };

/** POST sebagai akun staf yang masuk lewat {@link asAdmin}. */
type Post = <T>(
  path: string,
  body: ({ data: object } | { multipart: object }) & { headers?: Record<string, string> },
) => Promise<T>;

async function signIn(request: APIRequestContext, username: string) {
  const signedIn = await request.post("/api/v1/auth/login", {
    data: { username, password: devPassword() },
  });
  expect(signedIn.ok(), await signedIn.text()).toBe(true);
  const { access_token } = (await signedIn.json()) as { access_token: string };
  return { Authorization: `Bearer ${access_token}` };
}

export async function asAdmin(request: APIRequestContext, username = ADMIN): Promise<Post> {
  const headers = await signIn(request, username);
  return async (path, body) => {
    const response = await request.post(`/api/v1/admin/${path}`, {
      ...(body as object),
      headers: { ...headers, ...body.headers },
    });
    expect(response.ok(), await response.text()).toBe(true);
    return (await response.json()) as never;
  };
}

/** Paket kosong dengan mapel dan jenis ujian E2E. */
export const createPackage = (post: Post, name: string): Promise<{ id: string }> =>
  post("question-packages", {
    data: { name, subject_id: id("053"), exam_type_id: id("054"), grade_level: 12 },
  });

/** Bawaannya memakai paket berisi 10 soal pilihan ganda. */
export async function createExam(
  request: APIRequestContext,
  title: string,
  packageId = id("056"),
  shuffle = false,
  classId = KELAS,
): Promise<Exam> {
  const post = await asAdmin(request);
  const at = (minutes: number) => new Date(Date.now() + minutes * 60_000).toISOString();
  return post<Exam>("exams", {
    data: {
      title,
      subject_id: id("053"),
      exam_type_id: id("054"),
      package_id: packageId,
      duration_minutes: 60,
      kkm: 75,
      hide_token: false,
      shuffle_questions: shuffle,
      shuffle_options: shuffle,
      session_windows: [{ session_slot_id: id("052"), starts_at: at(-5), ends_at: at(90) }],
      class_ids: [classId],
    },
  });
}

/**
 * Melepas perangkat `e2e-siswa-b`: ujiannya dihapus dan sesinya diakhiri. Tanpa itu, tes berikutnya
 * yang masuk dari perangkat lain dalam semenit ditolak `account_in_use`.
 */
export async function releaseStudentB(request: APIRequestContext, exam: Exam): Promise<void> {
  const headers = await signIn(request, ADMIN);
  const deleted = await request.delete(`/api/v1/admin/exams/${exam.id}`, { headers });
  expect(deleted.ok(), await deleted.text()).toBe(true);
  const ended = await request.post(`/api/v1/admin/students/${id("059")}/end-session`, { headers });
  expect(ended.ok(), await ended.text()).toBe(true);
}

/** Mengembalikan cakupan pengawas sekolah E2E ke bawaan (ADR-0037); tenant-nya dipakai semua tes. */
export async function resetProctorScope(request: APIRequestContext): Promise<void> {
  const headers = await signIn(request, ADMIN);
  const relaxed = await request.patch("/api/v1/admin/access/policies/ABAC-05", {
    headers,
    data: { mode: "shadow" },
  });
  expect(relaxed.ok(), await relaxed.text()).toBe(true);
  const scope = await request.put("/api/v1/admin/settings", {
    headers,
    data: { proctor_scope: "all_exams" },
  });
  expect(scope.ok(), await scope.text()).toBe(true);
}

export async function startExam(page: Page, exam: Exam, total = TOTAL): Promise<void> {
  // Klien Vite memuat ulang halaman begitu tersambung lagi; build produksi tidak punya soket ini.
  await page.routeWebSocket(/\/\?token=/, () => undefined);
  await login(page, SISWA);
  await enterExam(page, exam, "Mulai");
  await expect(page.getByText(`Soal 1 dari ${total}`)).toBeVisible();
  // Renderer soal dimuat terpisah; paragrafnya baru ada setelah renderer itu siap.
  await expect(page.locator('[data-slot="markdown"] p').first()).toBeVisible({ timeout: 15_000 });
}

/** Dari daftar ujian ke halaman pengerjaan; melanjutkan juga meminta token (STU-02). */
export async function enterExam(
  page: Page,
  exam: Exam,
  action: "Mulai" | "Lanjutkan",
): Promise<void> {
  await expect(page).toHaveURL(/\/exam$/);
  if (action === "Lanjutkan") await page.getByRole("tab", { name: /^Berlangsung/ }).click();
  await page.getByRole("article", { name: exam.title }).getByRole("link", { name: action }).click();
  await page.getByLabel("Token ujian").fill(exam.token);
  await page.getByRole("checkbox").click();
  await page.getByRole("button", { name: /^(Mulai|Lanjutkan) Ujian$/ }).click();
}

/** Memilih opsi ke-`option` di setiap soal, mulai dari soal pertama. */
export async function answerAll(page: Page, option: number): Promise<void> {
  await page.getByRole("button", { name: /^Soal 1,/ }).click();
  for (let number = 1; number <= TOTAL; number++) {
    await expect(page.getByText(`Soal ${number} dari ${TOTAL}`)).toBeVisible();
    await page.getByRole("radio").nth(option).click();
    if (number < TOTAL) await page.getByRole("button", { name: "Berikutnya" }).click();
  }
}

/** Staf masuk lalu kembali ke Live Monitoring. Mengembalikan jumlah pemuatan penuh sesudahnya. */
export async function openMonitoring(
  page: Page,
  exam: Exam,
  username: string,
  student = SISWA_NAME,
): Promise<() => number> {
  await page.goto(`/admin/exams/${exam.id}/monitoring`);
  await expect(page).toHaveURL(/\/login/);
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password", { exact: true }).fill(devPassword());
  await page.getByRole("button", { name: "Masuk" }).click();
  await expect(page.getByText(exam.title)).toBeVisible();
  await expect(
    page.getByRole("list", { name: "Live Monitoring" }).getByRole("listitem"),
  ).toContainText(student);
  let loads = 0;
  page.on("load", () => (loads += 1));
  return () => loads;
}

/** Setelah halaman dimuat ulang, soal tertutup sampai siswa masuk layar penuh lagi (Q-152 a). */
export async function resumeExam(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Lanjutkan Ujian" }).click();
  await expect(page.getByText(/^Soal \d+ dari/)).toBeVisible();
}

/**
 * Memuat halaman dari awal. WebKit tidak menyimpan cookie `Secure` dari http://localhost, sehingga di
 * sana siswa masuk lagi, lalu kembali ke halaman yang sama.
 */
export async function reopen(page: Page, path: string, browser: string): Promise<void> {
  await page.goto(path);
  if (browser !== "webkit") return;
  await expect(page).toHaveURL(/\/login/);
  await page.getByLabel("Username").fill(SISWA);
  await page.getByLabel("Password", { exact: true }).fill(devPassword());
  await page.getByRole("button", { name: "Masuk" }).click();
}
