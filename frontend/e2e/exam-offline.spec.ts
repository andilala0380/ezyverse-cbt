// E2E alur 2 (FE §19; F1-13.3; PRD 6.6, STU-06): mulai ujian → putus jaringan → jawab 10 soal →
// jaringan pulih → semua tersimpan. Juga *Selesai* saat offline (Q-150 a) dan jawaban terakhir perangkat
// yang sesinya digantikan (Q-151 a). Data siswa dan paket soal dari `dev/e2e/exam.sql`; setiap tes
// membuat ujiannya sendiri lewat API sebagai `e2e-admin`.
import { expect, test, type Page } from "@playwright/test";

import { createExam, enterExam, reopen, resumeExam, startExam, TOTAL } from "./exam-support";
import { DEVICE_A, deviceContext, expectAccessible, login, SISWA } from "./support";

/** Memilih opsi ke-`option` di setiap soal, mulai dari soal pertama. */
async function answerAll(page: Page, option: number): Promise<void> {
  await page.getByRole("button", { name: /^Soal 1,/ }).click();
  for (let number = 1; number <= TOTAL; number++) {
    await expect(page.getByText(`Soal ${number} dari ${TOTAL}`)).toBeVisible();
    await page.getByRole("radio").nth(option).click();
    if (number < TOTAL) await page.getByRole("button", { name: "Berikutnya" }).click();
  }
}

const sync = (page: Page) =>
  page.waitForResponse((response) => response.url().endsWith("/answers/sync"));

test("putus jaringan, 10 soal dijawab, lalu semua tersimpan dan ujian terkumpul", async ({
  browser,
  request,
}, info) => {
  const exam = await createExam(request, `E2E offline ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await startExam(page, exam);

  await context.setOffline(true);
  await answerAll(page, 1);
  await expect(page.getByText(/Format soal gagal dimuat/)).toHaveCount(0);
  await expect(page.getByText(`${TOTAL} jawaban belum tersimpan di server.`)).toBeVisible({
    timeout: 15_000,
  });
  await expect(page.getByRole("button", { name: "Kirim sekarang" })).toBeVisible();
  await expectAccessible(page);

  const reply = sync(page);
  await context.setOffline(false);
  const online = Date.now();
  await expect(page.getByText("Semua jawaban tersimpan")).toBeVisible({ timeout: 15_000 });
  expect(Date.now() - online).toBeLessThan(15_000);
  const { results } = (await (await reply).json()) as { results: { applied: boolean }[] };
  expect(results).toHaveLength(TOTAL);
  expect(results.every((result) => result.applied)).toBe(true);

  // Dari server: halaman dimuat ulang dan setiap jawaban kembali.
  const state = page.waitForResponse((response) => response.url().endsWith("/state"));
  await reopen(page, `/exam/${exam.id}/kerjakan`, info.project.name);
  const { answers } = (await (await state).json()) as { answers: { version: number }[] };
  expect(answers).toHaveLength(TOTAL);
  await resumeExam(page);

  // Jawaban diubah lalu dikumpulkan saat offline; dikirim sendiri setelah koneksi pulih.
  await context.setOffline(true);
  await page.getByRole("button", { name: `Soal ${TOTAL}, dijawab` }).click();
  await page.getByRole("radio").nth(0).click();
  await page.getByRole("button", { name: "Selesai" }).click();
  await page.getByRole("button", { name: "Ya, Kumpulkan" }).click();
  // Kontras baru dapat dinilai setelah dialog selesai memudar masuk.
  await expect(page.getByRole("alertdialog", { name: "Menunggu koneksi" })).toHaveCSS(
    "opacity",
    "1",
  );
  await expectAccessible(page);
  await context.setOffline(false);
  await expect(page).toHaveURL(/\/hasil$/, { timeout: 15_000 });
  await expect(page.getByText("Ujian sudah dikumpulkan.")).toBeVisible();
  // Data ujian di perangkat ikut terhapus; browser menyelesaikannya di latar belakang.
  await expect
    .poll(() =>
      page.evaluate<string[]>("indexedDB.databases().then((all) => all.map((db) => db.name))"),
    )
    .toEqual([]);
  await context.close();
});

test("halaman dimuat ulang sebelum jawaban dan pengumpulan terkirim → dilanjutkan sendiri", async ({
  browser,
  request,
}, info) => {
  const exam = await createExam(request, `E2E muat ulang ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await startExam(page, exam);
  // Hanya simpan jawaban dan submit yang gagal, agar halaman dapat dimuat ulang.
  const blocked = /\/(answers\/.+|submit)$/;
  await page.route(blocked, (route) => route.abort());
  await answerAll(page, 2);
  await page.getByRole("button", { name: "Selesai" }).click();
  await page.getByRole("button", { name: "Ya, Kumpulkan" }).click();
  await expect(page.getByRole("alertdialog", { name: "Menunggu koneksi" })).toBeVisible();
  page.on("dialog", (dialog) => void dialog.accept());
  // Kembali lewat daftar ujian, seperti setelah masuk lagi: halaman pengerjaan terbuka sendiri dan
  // submit yang tersimpan di perangkat masih menunggu.
  await reopen(page, "/exam", info.project.name);
  await expect(page).toHaveURL(new RegExp(`/exam/${exam.id}/kerjakan$`));
  await expect(page.getByRole("alertdialog", { name: "Menunggu koneksi" })).toBeVisible();
  const reply = sync(page);
  await page.unroute(blocked);
  const { results } = (await (await reply).json()) as { results: { applied: boolean }[] };
  expect(results).toHaveLength(TOTAL);
  await expect(page).toHaveURL(new RegExp(`/exam/${exam.id}/hasil$`), { timeout: 15_000 });
  await context.close();
});

test("sesi digantikan → jawaban yang tertunda terkirim sebelum dialog", async ({
  browser,
  request,
}, info) => {
  const exam = await createExam(request, `E2E digantikan ${info.project.name} ${Date.now()}`);
  const first = await deviceContext(browser, DEVICE_A);
  const page = await first.newPage();
  await startExam(page, exam);
  const second = await deviceContext(browser, DEVICE_A);
  const other = await second.newPage();
  await other.goto("/login");

  const blocked = /\/answers\/.+$/;
  await page.route(blocked, (route) => route.abort());
  await page.getByRole("radio").nth(1).click();
  await expect(page.getByText("Menyimpan…")).toBeVisible();
  await page.unroute(blocked);
  const reply = sync(page);
  await login(other, SISWA);
  expect((await reply).status()).toBe(200);
  await expect(page.getByRole("alertdialog")).toContainText("Sesi berakhir");
  await enterExam(other, exam, "Lanjutkan");
  await expect(other.getByRole("button", { name: "Soal 1, dijawab" })).toBeVisible();
  await second.close();
  await first.close();
});
