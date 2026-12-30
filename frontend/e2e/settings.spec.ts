// E2E F2-06.2 (PRD PRC-11, SET-02; Q-172): sakelar Kumpulkan otomatis di halaman Pengaturan terhadap
// backend dev nyata. Hanya permintaan menyalakan yang dijawab tiruan: bila sungguhan, worker mengumpulkan
// semua peserta lama di database dev. Penyimpanannya diuji di `bins/ezcbt-api/tests/e2e/settings.rs`.
import { expect, test, type Page } from "@playwright/test";

import { ADMIN, DEVICE_A, deviceContext, expectAccessible, login, PENGAWAS } from "./support";

const NAME = "Kumpulkan otomatis saat waktu habis";
const SETTINGS = "/api/v1/admin/settings";
const PREVIEW = `${SETTINGS}/auto-submit-preview`;
const toggle = (page: Page) => page.getByRole("switch", { name: NAME });

test("admin melihat jumlah siswa sebelum menyalakan, lalu dapat mematikan lagi", async ({
  browser,
}) => {
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await login(page, ADMIN);
  await page.getByRole("link", { name: "Pengaturan", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Pengaturan" })).toBeVisible();
  await expect(toggle(page)).not.toBeChecked();
  await expectAccessible(page);

  const dialog = page.getByRole("alertdialog", { name: "Nyalakan kumpulkan otomatis?" });
  const counted = page.waitForResponse((response) => response.url().endsWith(PREVIEW));
  await toggle(page).click();
  const { total } = (await (await counted).json()) as { total: number };
  await expect(
    dialog.getByText(
      total === 0 ? /^Saat ini tidak ada siswa/ : new RegExp(`^${total} siswa sudah melewati`),
    ),
  ).toBeVisible();
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Batal" }).click();
  await expect(dialog).toBeHidden();
  await expect(toggle(page)).not.toBeChecked();

  const saved: unknown[] = [];
  await page.route(`**${SETTINGS}`, (route) => {
    if (route.request().method() !== "PUT") return route.continue();
    const body = route.request().postDataJSON() as { auto_submit_expired: boolean };
    saved.push(body);
    return body.auto_submit_expired ? route.fulfill({ json: body }) : route.continue();
  });
  await toggle(page).click();
  await dialog.getByRole("button", { name: "Nyalakan" }).click();
  await expect(dialog).toBeHidden();
  await expect(toggle(page)).toBeChecked();
  await toggle(page).click();
  await expect(toggle(page)).not.toBeChecked();
  expect(saved).toEqual([{ auto_submit_expired: true }, { auto_submit_expired: false }]);
  await context.close();
});

test("pengawas tidak melihat menu dan halaman Pengaturan", async ({ browser }) => {
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await login(page, PENGAWAS);
  await expect(page).toHaveURL(/\/admin$/);
  await expect(page.getByRole("link", { name: "Ujian", exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: "Pengaturan" })).toHaveCount(0);
  // Bukan `goto`: WebKit tidak menyimpan cookie `Secure` dari http://localhost.
  await page.evaluate(`history.pushState({}, "", "/admin/settings");
    dispatchEvent(new PopStateEvent("popstate"));`);
  await expect(page.getByText("Anda tidak memiliki akses ke halaman ini.")).toBeVisible();
  await context.close();
});
