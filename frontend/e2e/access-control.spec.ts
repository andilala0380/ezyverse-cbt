// E2E F0-25: Tinjauan Akses di halaman Kontrol Akses terhadap backend dev nyata. "Siapa bisa X"
// dan "Y bisa apa" saling terhubung (PRD 3.7).
import { expect, test } from "@playwright/test";

import { ADMIN, DEVICE_A, deviceContext, expectAccessible, login, STAF } from "./support";

test("admin sekolah meninjau siapa bisa master:view lalu akses e2e-staf", async ({ browser }) => {
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await login(page, ADMIN);
  await expect(page).toHaveURL(/\/admin$/);

  await page.getByRole("link", { name: "Kontrol Akses" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Kontrol Akses" })).toBeVisible();
  await expect(page.getByRole("tab", { name: "Peran" })).toBeVisible();
  await page.getByRole("tab", { name: "Tinjauan Akses" }).click();
  await expect(page).toHaveURL(/tab=review/);

  const permission = page.getByRole("combobox", { name: "Izin" });
  await permission.fill("master:view");
  await page.getByRole("option", { name: "master:view", exact: true }).click();
  // e2e-staf memegang izin ini lewat E2E Peran A dan lewat peran sistem Guru: satu baris per jalur.
  const holder = page
    .getByRole("row", { name: /E2E Peran A/ })
    .getByRole("button", { name: `Lihat akses ${STAF}` });
  await expect(holder).toBeVisible();
  await expectAccessible(page);

  await holder.click();
  const whatCan = page.getByRole("region", { name: "Y bisa apa" });
  await expect(whatCan.getByRole("heading", { name: "Y bisa apa" })).toBeFocused();
  await expect(whatCan.getByText(STAF, { exact: false }).first()).toBeVisible();
  await expect(whatCan.getByText("master:view", { exact: true }).first()).toBeVisible();
  await expectAccessible(page);
  await context.close();
});
