// E2E F0-25: Tinjauan Akses di halaman Kontrol Akses terhadap backend dev nyata. "Siapa bisa X"
// dan "Y bisa apa" saling terhubung (PRD 3.7). F2-09.4: menegakkan penugasan pengawas (alur 7).
import { expect, test } from "@playwright/test";

import { createExam, openMonitoring, resetProctorScope } from "./exam-support";
import {
  ADMIN,
  DEVICE_A,
  DEVICE_B,
  deviceContext,
  expectAccessible,
  login,
  PENGAWAS,
  STAF,
} from "./support";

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

test.describe("cakupan pengawas (alur 7, ADR-0037)", () => {
  test.beforeEach(({ request }) => resetProctorScope(request));
  test.afterEach(({ request }) => resetProctorScope(request));

  test("admin membatasi pengawas, menegakkannya, lalu mengembalikannya", async ({
    browser,
    request,
  }) => {
    const exam = await createExam(request, `E2E Cakupan ${Date.now()}`);
    const adminContext = await deviceContext(browser, DEVICE_A);
    const admin = await adminContext.newPage();
    await login(admin, ADMIN);
    await admin.getByRole("link", { name: "Kontrol Akses" }).click();
    await admin.getByRole("tab", { name: "Kebijakan" }).click();
    const choose = async (name: string, option: string) => {
      await admin.getByRole("combobox", { name }).click();
      await admin.getByRole("option", { name: option, exact: true }).click();
    };

    await choose("Cakupan pengawas", "Hanya yang ditugaskan");
    await expect(admin.getByText(/Belum ada yang ditolak\. Akses di luar penugasan/)).toBeVisible();

    // Pengawas tanpa penugasan ujian masih masuk, dan dicatat.
    const proctorContext = await deviceContext(browser, DEVICE_B);
    const proctor = await proctorContext.newPage();
    await openMonitoring(proctor, exam, PENGAWAS);
    const roster = proctor.getByRole("list", { name: "Live Monitoring" });

    await choose("Mode ABAC-05", "Ditegakkan");
    const dialog = admin.getByRole("alertdialog", { name: "Tegakkan ABAC-05?" });
    await expect(dialog.getByRole("listitem").filter({ hasText: `${PENGAWAS}:` })).toContainText(
      "exams:monitor",
    );
    await expectAccessible(admin);
    await dialog.getByRole("button", { name: "Tegakkan" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(admin.getByText(/^Ditegakkan:/)).toBeVisible();
    await expectAccessible(admin);

    // Halaman pengawas yang sedang terbuka ikut tertutup.
    await expect(
      proctor.getByText("Anda tidak memiliki izin untuk melakukan tindakan ini."),
    ).toBeVisible();
    await expect(roster).toHaveCount(0);

    await choose("Mode ABAC-05", "Dicatat saja");
    await expect(admin.getByText(/Belum ada yang ditolak\. Akses di luar penugasan/)).toBeVisible();
    await proctor.getByRole("button", { name: "Coba lagi" }).click();
    await expect(roster).toBeVisible();

    await proctorContext.close();
    await adminContext.close();
  });
});
