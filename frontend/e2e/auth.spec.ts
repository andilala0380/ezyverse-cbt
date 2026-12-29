// E2E F0-24 (Q-091 (a)): login, konflik perangkat, force_logout, dan ganti peran terhadap backend
// dev nyata. Alur 1 penuh (reset login disetujui pengawas) menjadi kriteria F2-11.
import { expect, test } from "@playwright/test";

import {
  DEVICE_A,
  DEVICE_B,
  deviceContext,
  expectAccessible,
  login,
  SISWA,
  SISWA_B,
  STAF,
} from "./support";

test("login siswa berhasil masuk ke area ujian", async ({ browser }) => {
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await page.goto("/login");
  await expectAccessible(page);
  await login(page, SISWA);
  await expect(page).toHaveURL(/\/exam$/);
  await expectAccessible(page);
  await context.close();
});

test("perangkat lain saat akun terhubung → ResetLoginModal", async ({ browser }) => {
  const first = await deviceContext(browser, DEVICE_A);
  const firstPage = await first.newPage();
  // Menunggu WebSocket tersambung: ping pertama mencatat presence perangkat A.
  const connected = firstPage.waitForEvent("websocket");
  await login(firstPage, SISWA_B);
  await expect(firstPage).toHaveURL(/\/exam$/);
  await (await connected).waitForEvent("framesent");

  const second = await deviceContext(browser, DEVICE_B);
  const page = await second.newPage();
  await login(page, SISWA_B);
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("Akun sedang dipakai");
  await expect(dialog.getByRole("button", { name: "Ajukan Reset Login" })).toBeVisible();
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Batal" }).click();
  await expect(dialog).toBeHidden();
  await second.close();
  await first.close();
});

test("login ulang di perangkat yang sama → sesi lama menerima force_logout", async ({
  browser,
}) => {
  const first = await deviceContext(browser, DEVICE_A);
  const firstPage = await first.newPage();
  const connected = firstPage.waitForEvent("websocket");
  await login(firstPage, SISWA);
  await expect(firstPage).toHaveURL(/\/exam$/);
  await (await connected).waitForEvent("framesent");

  // Perangkat yang sama (BE §8.4): login diterima dan sesi lama dicabut + force_logout.
  const second = await deviceContext(browser, DEVICE_A);
  const page = await second.newPage();
  await login(page, SISWA);
  await expect(page).toHaveURL(/\/exam$/);

  const ended = firstPage.getByRole("alertdialog");
  await expect(ended).toContainText("Sesi berakhir");
  await expectAccessible(firstPage);
  await ended.getByRole("button", { name: "Masuk kembali" }).click();
  await expect(firstPage).toHaveURL(/\/login$/);
  await second.close();
  await first.close();
});

test("staf mengganti peran lewat Bertindak sebagai", async ({ browser }) => {
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await login(page, STAF);
  await expect(page).toHaveURL(/\/admin$/);

  // Peran sistem dari users.role tetap aktif; DSD hanya membatasi E2E Peran A dan B.
  const trigger = page.getByRole("button", { name: /^Bertindak sebagai:/ });
  await expect(trigger).toContainText("E2E Peran A");
  await expect(trigger).not.toContainText("E2E Peran B");
  await expectAccessible(page);
  await trigger.click();
  await page.getByRole("checkbox", { name: "E2E Peran A" }).click();
  await page.getByRole("checkbox", { name: "E2E Peran B" }).click();
  await page.getByRole("button", { name: "Terapkan" }).click();
  await expect(trigger).toContainText("E2E Peran B");
  await expect(trigger).not.toContainText("E2E Peran A");
  await context.close();
});
