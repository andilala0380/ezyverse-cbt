// E2E anti-cheat klien (F1-14.2; PRD AC-01, 02, 04; Q-152 a) terhadap server asli dengan batas strike
// bawaan 5. Playwright selalu menganggap halaman berfokus, jadi pindah jendela ditiru dengan event
// `blur`; keluar layar penuh memakai API browser yang sebenarnya.
import { expect, test, type Page } from "@playwright/test";

import { createExam, startExam } from "./exam-support";
import { DEVICE_A, deviceContext, expectAccessible } from "./support";

const LIMIT = 5;
const warning = (page: Page) => page.getByRole("alertdialog", { name: "Peringatan pelanggaran" });
const blur = (page: Page) => page.evaluate("window.dispatchEvent(new Event('blur'))");
/** Browser masuk dan keluar layar penuh secara asinkron, jadi keadaannya ditunggu. */
const expectFullscreen = (page: Page, expected: boolean) =>
  expect.poll(() => page.evaluate<boolean>("document.fullscreenElement !== null")).toBe(expected);

/** Status jawaban server untuk setiap indikasi yang dikirim halaman. */
function indicators(page: Page): number[] {
  const sent: number[] = [];
  page.on("response", (response) => {
    if (response.url().endsWith("/indicators")) sent.push(response.status());
  });
  return sent;
}

test("pelanggaran berulang sampai batas sekolah → diblokir dan keluar ke daftar ujian", async ({
  browser,
  request,
}, info) => {
  const exam = await createExam(request, `E2E pelanggaran ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  const sent = indicators(page);
  await startExam(page, exam);
  await page.getByRole("radio").nth(1).click();

  const supported = await page.evaluate<boolean>("document.fullscreenEnabled");
  await expectFullscreen(page, supported);
  for (let strike = 1; strike < LIMIT; strike++) {
    if (strike === 1 && supported) await page.evaluate("document.exitFullscreen()");
    else await blur(page);
    await expect(warning(page)).toContainText(`Pelanggaran ke-${strike} dari maksimal ${LIMIT}.`);
    if (strike === 1) {
      await expect(warning(page)).toHaveCSS("opacity", "1");
      await expectAccessible(page);
    }
    await page.getByRole("button", { name: "Kembali" }).click();
    await expect(warning(page)).toBeHidden();
    await expectFullscreen(page, supported);
  }
  await blur(page);
  await expect(page).toHaveURL(/\/exam$/);
  await expect(page.getByText("Ujian diblokir. Hubungi pengawas untuk membukanya.")).toBeVisible();
  await expectFullscreen(page, false);
  await page.getByRole("tab", { name: /^Berlangsung/ }).click();
  await expect(page.getByRole("article", { name: exam.title })).toContainText("Diblokir");
  // Browser biasa tidak dituduh memakai ekstensi pemalsu fokus.
  expect(sent).toEqual([]);
  await context.close();
});

test("pelanggaran saat offline dikirim setelah koneksi pulih", async ({
  browser,
  request,
}, info) => {
  const exam = await createExam(request, `E2E laporan ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await startExam(page, exam);
  await context.setOffline(true);
  await blur(page);
  await expect(warning(page)).toContainText("Pelanggaran ini dicatat untuk pengawas.");
  const reply = page.waitForResponse((response) => response.url().endsWith("/violations"));
  await context.setOffline(false);
  expect((await reply).status()).toBe(200);
  await expect(warning(page)).toContainText(`Pelanggaran ke-1 dari maksimal ${LIMIT}.`);
  await context.close();
});

test("ekstensi pemalsu fokus → pemberitahuan dan indikasi, bukan strike", async ({
  browser,
  request,
}, info) => {
  const exam = await createExam(request, `E2E ekstensi ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  // Seperti "Always Visible": getter bawaan diganti sebelum halaman berjalan.
  await page.addInitScript(
    `Object.defineProperty(Document.prototype, "hidden", { configurable: true, get: () => false });`,
  );
  const sent = indicators(page);
  await startExam(page, exam);
  await expect(page.getByText("Ekstensi browser mengubah deteksi jendela ujian.")).toBeVisible();
  await expectAccessible(page);
  await expect.poll(() => sent).toEqual([200]);
  await expect(warning(page)).toBeHidden();
  await page.getByRole("button", { name: "Tutup" }).click();
  await expect(page.getByText("Ekstensi browser mengubah deteksi jendela ujian.")).toBeHidden();
  await context.close();
});
