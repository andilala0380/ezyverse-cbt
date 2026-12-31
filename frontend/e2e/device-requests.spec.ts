// Alur 1 (FE §19; PRD AUTH-04..06, PRC-09) terhadap server asli: siswa meminta izin di halaman login,
// pengawas memutuskannya di Live Monitoring, lalu halaman login siswa berjalan sendiri.
import { expect, test, type Browser, type Page } from "@playwright/test";

import {
  createExam,
  enterExam,
  KELAS_B,
  openMonitoring,
  releaseStudentB,
  SISWA_B_NAME,
  type Exam,
} from "./exam-support";
import {
  ADMIN,
  DEVICE_A,
  DEVICE_B,
  DEVICE_C,
  deviceConnected,
  deviceContext,
  expectAccessible,
  login,
  PENGAWAS,
  SISWA_B,
} from "./support";

test.use({ actionTimeout: 15_000 });

const panel = (page: Page) => page.getByRole("region", { name: /^Siswa Login di Perangkat Lain/ });
/** Kartu di halaman staf mana pun (PRD NTF-03). */
const notices = (page: Page) => page.getByRole("list", { name: /^Perangkat siswa/ });
/** Isi lonceng yang dibuka (PRD NTF-05). */
const bell = (page: Page) => page.getByRole("region", { name: "Notifikasi", exact: true });
const openBell = (page: Page, name: RegExp) => page.getByRole("button", { name }).click();
const waiting = (page: Page) => page.getByRole("dialog", { name: "Menunggu Izin Pengawas" });
/** Halaman login mencoba lagi tiap 5 detik. */
const RETRY = { timeout: 20_000 };

let exam: Exam;

test.beforeEach(async ({ request }, info) => {
  const title = `E2E perangkat ${info.project.name} ${Date.now()}`;
  exam = await createExam(request, title, undefined, false, KELAS_B);
});

test.afterEach(async ({ request }) => releaseStudentB(request, exam));

/** Masuk sebagai `e2e-siswa-b` dari perangkat `device`. */
async function student(browser: Browser, device: string): Promise<Page> {
  const context = await deviceContext(browser, device);
  const page = await context.newPage();
  await login(page, SISWA_B);
  return page;
}

test("alur 1: reset login diajukan siswa, disetujui pengawas, lalu siswa masuk", async ({
  browser,
  page,
}) => {
  test.setTimeout(120_000);
  const loads = await openMonitoring(page, exam, ADMIN, SISWA_B_NAME);
  await expect(panel(page)).toBeHidden();
  // Pengawas lain sedang membuka halaman yang bukan Live Monitoring.
  const other = await (await browser.newContext()).newPage();
  const listening = deviceConnected(other);
  await login(other, PENGAWAS);
  await listening;

  const first = await (await deviceContext(browser, DEVICE_A)).newPage();
  const connected = deviceConnected(first);
  await login(first, SISWA_B);
  await expect(first).toHaveURL(/\/exam$/);
  await connected;

  const second = await student(browser, DEVICE_B);
  await second.getByRole("button", { name: "Ajukan Reset Login" }).click();
  await expect(waiting(second)).toBeVisible();
  await expectAccessible(second);

  await expect(notices(other)).toContainText(SISWA_B_NAME);
  await expect(notices(other)).toContainText("Minta reset login");
  await expectAccessible(other);
  await expect(panel(page)).toContainText("Siswa Login di Perangkat Lain (1)");
  await expect(panel(page)).toContainText("Minta reset login");
  await expect(panel(page)).not.toContainText("Menunggu > 15 menit");
  await expectAccessible(page);
  await page.getByRole("button", { name: `Izinkan ${SISWA_B_NAME}` }).click();
  await expect(page.getByText(`${SISWA_B_NAME} diizinkan.`)).toBeVisible();
  await expect(panel(page)).toBeHidden();
  await expect(other.getByText("Minta reset login")).toBeHidden();
  await other.context().close();

  await expect(second).toHaveURL(/\/exam$/, RETRY);
  await expect(first.getByRole("alertdialog", { name: "Sesi berakhir" })).toBeVisible();
  expect(loads()).toBe(0);
  await first.context().close();
  await second.context().close();
});

test("Keluarkan sesi lama dari notifikasi login ditolak (AUTH-07)", async ({ browser, page }) => {
  test.setTimeout(150_000);
  const listening = deviceConnected(page);
  await login(page, ADMIN);
  await listening;
  const first = await (await deviceContext(browser, DEVICE_A)).newPage();
  const connected = deviceConnected(first);
  await login(first, SISWA_B);
  await expect(first).toHaveURL(/\/exam$/);
  await connected;

  // Login ditolak dikabarkan paling sering sekali per menit per siswa (Q-157), dan tes sebelumnya bisa
  // baru saja memicunya.
  const second = await student(browser, DEVICE_B);
  await expect(async () => {
    await login(second, SISWA_B);
    await expect(notices(page)).toContainText("Login ditolak", { timeout: 3_000 });
  }).toPass({ timeout: 90_000, intervals: [10_000] });
  await page.getByRole("button", { name: `Keluarkan sesi lama ${SISWA_B_NAME}` }).click();
  const dialog = page.getByRole("alertdialog", { name: `Keluarkan sesi lama ${SISWA_B_NAME}?` });
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Keluarkan sesi lama" }).click();
  await expect(page.getByText("Sesi lama diakhiri. Siswa dapat masuk kembali.")).toBeVisible();
  await expect(notices(page)).toBeHidden();
  await expect(first.getByRole("alertdialog", { name: "Sesi berakhir" })).toBeVisible();

  await login(second, SISWA_B);
  await expect(second).toHaveURL(/\/exam$/);
  await first.context().close();
  await second.context().close();
});

test("pindah perangkat saat ujian: ditolak massal dengan alasan, lalu diizinkan dan dilanjutkan", async ({
  browser,
  browserName,
  page,
}) => {
  test.setTimeout(180_000);
  const other = await (await browser.newContext()).newPage();
  const listening = deviceConnected(other);
  await login(other, PENGAWAS);
  await listening;
  const loads = await openMonitoring(page, exam, ADMIN, SISWA_B_NAME);
  const first = await student(browser, DEVICE_A);
  await enterExam(first, exam, "Mulai");
  await expect(first.getByText(/^Soal 1 dari/)).toBeVisible();
  await first.getByRole("radio").first().click();
  await expect(page.getByRole("list", { name: "Live Monitoring" })).toContainText(
    "1 dari 10 soal",
    {
      timeout: 20_000,
    },
  );

  // Selama ujian izin langsung diminta, tanpa *Ajukan Reset Login*.
  const second = await student(browser, DEVICE_B);
  const third = await student(browser, DEVICE_C);
  await expect(waiting(second)).toBeVisible();
  await expect(waiting(third)).toBeVisible();
  await expect(panel(page)).toContainText("Siswa Login di Perangkat Lain (2)");
  await expect(panel(page).getByText("Pindah perangkat saat ujian")).toHaveCount(2);

  // Kartu yang ditutup tetap ada di lonceng, juga sesudah halaman dimuat ulang (NTF-02, NTF-05).
  await other.getByRole("button", { name: `Tutup notifikasi ${SISWA_B_NAME}` }).click();
  await expect(notices(other)).toBeHidden();
  const entry = bell(other)
    .getByRole("listitem")
    .filter({ hasText: "Minta izin pindah perangkat" })
    .filter({ hasText: exam.title });
  await expectAccessible(other);
  await openBell(other, /^Buka notifikasi, .*belum dibaca$/);
  await expect(entry).toHaveCount(2, RETRY);
  await expectAccessible(other);
  // Cookie sesi tidak bertahan di WebKit lewat http, jadi di sana memuat ulang berarti masuk lagi.
  if (browserName === "webkit") await login(other, PENGAWAS);
  else await other.reload();
  await openBell(other, /^Buka notifikasi/);
  await expect(entry).toHaveCount(2);
  await entry.first().getByRole("link").click();
  await expect(other).toHaveURL(new RegExp(`/admin/exams/${exam.id}/monitoring$`));
  await expect(bell(other)).toBeHidden();
  await other.context().close();

  await panel(page).getByRole("button", { name: "Pilih Banyak" }).click();
  await panel(page).getByRole("checkbox", { name: "Pilih semua hasil (2)" }).click();
  await expectAccessible(page);
  await panel(page).getByRole("button", { name: "Tolak Terpilih (2)" }).click();
  const dialog = page.getByRole("dialog", { name: "Tolak 2 permintaan?" });
  await dialog.getByLabel("Alasan (opsional)").fill("Pakai perangkat pertama.");
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Tolak" }).click();
  await expect(page.getByText("2 permintaan ditolak.")).toBeVisible();
  await expect(panel(page)).toBeHidden();
  for (const refused of [second, third]) {
    await expect(refused.getByRole("alert")).toContainText(
      "Alasan: Pakai perangkat pertama.",
      RETRY,
    );
    await expect(waiting(refused)).toBeHidden();
  }

  await login(second, SISWA_B);
  await expect(waiting(second)).toBeVisible();
  await page.getByRole("button", { name: `Izinkan ${SISWA_B_NAME}` }).click();
  await expect(second).toHaveURL(/\/exam$/, RETRY);
  await expect(first.getByRole("alertdialog", { name: "Sesi berakhir" })).toBeVisible();
  await enterExam(second, exam, "Lanjutkan");
  await expect(second.getByText(/^Soal \d+ dari/)).toBeVisible();
  // Jawaban dari perangkat pertama ikut terbawa.
  await expect(second.getByRole("radio").first()).toBeChecked();
  expect(loads()).toBe(0);
  for (const each of [first, second, third]) await each.context().close();
});
