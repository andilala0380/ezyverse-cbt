// E2E Live Monitoring (F2-02.3; PRD PRC-01, 7.3) terhadap server asli: pengawas membuka halaman satu
// kali, lalu angka kartu mengikuti siswa di browser lain tanpa muat ulang.
import { expect, test, type Page } from "@playwright/test";

import { answerAll, createExam, enterExam, TOTAL, type Exam } from "./exam-support";
import {
  ADMIN,
  DEVICE_A,
  deviceContext,
  devPassword,
  expectAccessible,
  login,
  SISWA,
} from "./support";

// Tindakan yang macet gagal dengan sebabnya, bukan karena batas waktu tes.
test.use({ actionTimeout: 15_000 });

const NAME = "Siswa E2E";
const cards = (page: Page) => page.getByRole("group", { name: "Saring status" });
const card = (page: Page, status: string) =>
  cards(page).getByRole("button", { name: new RegExp(`^${status}`) });
const participant = (page: Page) =>
  page.getByRole("list", { name: "Live Monitoring" }).getByRole("listitem");

/** Satu-satunya peserta berada di `status`, dan kartu lainnya nol. */
async function expectStatus(page: Page, status: string, timeout = 20_000): Promise<void> {
  await expect(card(page, status)).toHaveText(`${status}1`, { timeout });
  for (const other of ["Belum Masuk", "Sudah Masuk", "Sedang Ujian", "Diblokir", "Selesai"]) {
    if (other !== status) await expect(card(page, other)).toHaveText(`${other}0`);
  }
  await expect(card(page, "Total Peserta")).toHaveText("Total Peserta1");
}

/** Pengawas masuk lalu kembali ke halaman ujian ini. Mengembalikan jumlah pemuatan penuh sesudahnya. */
async function openMonitoring(page: Page, exam: Exam): Promise<() => number> {
  await page.goto(`/admin/exams/${exam.id}/monitoring`);
  await expect(page).toHaveURL(/\/login/);
  await page.getByLabel("Username").fill(ADMIN);
  await page.getByLabel("Password", { exact: true }).fill(devPassword());
  await page.getByRole("button", { name: "Masuk" }).click();
  await expect(page.getByText(exam.title)).toBeVisible();
  await expect(participant(page)).toContainText(NAME);
  let loads = 0;
  page.on("load", () => (loads += 1));
  return () => loads;
}

test("masuk, mulai, menjawab, dan selesai tampil di halaman pengawas tanpa muat ulang", async ({
  browser,
  page,
  request,
}, info) => {
  test.setTimeout(180_000);
  const exam = await createExam(request, `E2E pantau ${info.project.name} ${Date.now()}`);
  const loads = await openMonitoring(page, exam);
  // Siswa dari tes sebelumnya masih tercatat masuk sampai sekitar 55 detik (ADR-0024).
  await expectStatus(page, "Belum Masuk", 70_000);
  await expect(page.getByText(/^Realtime terputus/)).toBeHidden();
  await expectAccessible(page);

  const context = await deviceContext(browser, DEVICE_A);
  const student = await context.newPage();
  await login(student, SISWA);
  await expect(student).toHaveURL(/\/exam$/);
  await expectStatus(page, "Sudah Masuk");

  await enterExam(student, exam, "Mulai");
  await expectStatus(page, "Sedang Ujian");
  await expect(participant(page)).toContainText(`0 dari ${TOTAL} soal`);
  // Tenggat dimuat setelah siswa mulai, tanpa menunggu tindakan pengawas.
  await expect(participant(page)).toContainText(/(59|60) menit/, { timeout: 20_000 });

  await student.getByRole("radio").first().click();
  await expect(participant(page)).toContainText(`1 dari ${TOTAL} soal`, { timeout: 20_000 });

  await page.getByRole("button", { name: "Tampilan tabel" }).click();
  await expect(page.getByRole("table")).toContainText(`1 dari ${TOTAL} soal`);
  await expectAccessible(page);

  // Ujian hanya dapat dikumpulkan bila semua soal dijawab; *Selesai* ada di soal terakhir.
  await answerAll(student, 1);
  await expect(page.getByRole("table")).toContainText(`${TOTAL} dari ${TOTAL} soal`, {
    timeout: 20_000,
  });
  await student.getByRole("button", { name: "Selesai" }).click();
  await student.getByRole("button", { name: "Ya, Kumpulkan" }).click();
  await expectStatus(page, "Selesai");
  expect(loads()).toBe(0);
  await context.close();
});

test("pelanggaran dan pemblokiran tampil di halaman pengawas; kartu menyaring", async ({
  browser,
  page,
  request,
}, info) => {
  test.setTimeout(120_000);
  const exam = await createExam(request, `E2E pantau blokir ${info.project.name} ${Date.now()}`);
  const loads = await openMonitoring(page, exam);
  const context = await deviceContext(browser, DEVICE_A);
  const student = await context.newPage();
  await login(student, SISWA);
  await enterExam(student, exam, "Mulai");
  await expectStatus(page, "Sedang Ujian");

  const warning = student.getByRole("alertdialog", { name: "Peringatan pelanggaran" });
  for (let strike = 1; strike <= 5; strike++) {
    await expect(student.getByText(`Soal 1 dari ${TOTAL}`)).toBeVisible();
    await student.evaluate("window.dispatchEvent(new Event('blur'))");
    await expect(participant(page)).toContainText(`${strike} dari 5 pelanggaran`, {
      timeout: 20_000,
    });
    if (strike === 5) break;
    await expect(warning).toContainText(`Pelanggaran ke-${strike} dari maksimal 5.`);
    await student.getByRole("button", { name: "Kembali" }).click();
    await expect(warning).toBeHidden();
  }
  await expectStatus(page, "Diblokir");

  await card(page, "Sedang Ujian").click();
  await expect(page.getByText("Tidak ada peserta yang cocok dengan saringan.")).toBeVisible();
  await card(page, "Diblokir").click();
  await expect(participant(page)).toContainText(NAME);
  expect(loads()).toBe(0);
  await context.close();
});
