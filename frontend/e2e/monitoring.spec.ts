// E2E Live Monitoring (F2-02.3; PRD PRC-01, 7.3) terhadap server asli: pengawas membuka halaman satu
// kali, lalu angka kartu mengikuti siswa di browser lain tanpa muat ulang.
import { expect, test, type Page } from "@playwright/test";

import {
  answerAll,
  createExam,
  enterExam,
  openMonitoring,
  resumeExam,
  SISWA_NAME,
  TOTAL,
} from "./exam-support";
import {
  ADMIN,
  DEVICE_A,
  deviceContext,
  expectAccessible,
  login,
  PENGAWAS,
  SISWA,
} from "./support";

// Tindakan yang macet gagal dengan sebabnya, bukan karena batas waktu tes.
test.use({ actionTimeout: 15_000 });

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

test("masuk, mulai, menjawab, dan selesai tampil di halaman pengawas tanpa muat ulang", async ({
  browser,
  page,
  request,
}, info) => {
  test.setTimeout(180_000);
  const exam = await createExam(request, `E2E pantau ${info.project.name} ${Date.now()}`);
  const loads = await openMonitoring(page, exam, ADMIN);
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
  const loads = await openMonitoring(page, exam, ADMIN);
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
  await expect(participant(page)).toContainText(SISWA_NAME);
  expect(loads()).toBe(0);
  await context.close();
});

/** Membuka `action` dari menu satu-satunya peserta. */
async function choose(page: Page, action: string): Promise<void> {
  await page.getByRole("button", { name: `Aksi ${SISWA_NAME}` }).click();
  await page.getByRole("menuitem", { name: action }).click();
}

const menuItems = async (page: Page) => {
  await page.getByRole("button", { name: `Aksi ${SISWA_NAME}` }).click();
  // Fokus pindah ke menu sesaat setelah terbuka; sebelum itu `Esc` tidak sampai ke menu.
  await expect(page.getByRole("menu")).toBeFocused();
  const items = await page.getByRole("menuitem").allTextContents();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toBeHidden();
  return items;
};

test("aksi pengawas: peringatkan, tambah waktu, buka blokir, paksa kumpul, buka kembali, keluarkan (F2-03.5)", async ({
  browser,
  page,
  request,
}, info) => {
  test.setTimeout(180_000);
  const exam = await createExam(request, `E2E aksi ${info.project.name} ${Date.now()}`);
  const loads = await openMonitoring(page, exam, ADMIN);
  const context = await deviceContext(browser, DEVICE_A);
  const student = await context.newPage();
  await login(student, SISWA);
  await enterExam(student, exam, "Mulai");
  await expectStatus(page, "Sedang Ujian");
  await expect(participant(page)).toContainText(/(59|60) menit/, { timeout: 20_000 });

  await choose(page, "Peringatkan");
  const warn = page.getByRole("dialog", { name: `Peringatkan ${SISWA_NAME}` });
  await expect(warn).toBeVisible();
  await expectAccessible(page);
  await warn.getByRole("button", { name: "Fokus pada layar ujian Anda." }).click();
  await warn.getByRole("button", { name: "Kirim" }).click();
  await expect(page.getByText(`Peringatan dikirim ke ${SISWA_NAME}.`)).toBeVisible();
  // Fokus kembali ke menu peserta (FE §15).
  await expect(page.getByRole("button", { name: `Aksi ${SISWA_NAME}` })).toBeFocused();
  // Sisi siswa (F2-03.6): hanya *Saya Mengerti* yang menutup teguran (STU-11, FE §15).
  const reprimand = student.getByRole("alertdialog", { name: "Peringatan dari pengawas" });
  await expect(reprimand).toContainText("Fokus pada layar ujian Anda.");
  // Dikirim ke dialognya saja: `Esc` sungguhan juga mengeluarkan WebKit dari layar penuh.
  await reprimand.dispatchEvent("keydown", { key: "Escape", code: "Escape" });
  await expectAccessible(student);
  await expect(reprimand).toBeVisible();
  const acknowledged = student.waitForResponse(/\/warnings\/[^/]+\/ack$/);
  await reprimand.getByRole("button", { name: "Saya Mengerti" }).click();
  expect((await acknowledged).status()).toBe(200);
  await expect(reprimand).toBeHidden();

  await choose(page, "Tambah Waktu");
  const extend = page.getByRole("dialog", { name: `Tambah waktu ${SISWA_NAME}` });
  await extend.getByRole("button", { name: "+15" }).click();
  await extend.getByLabel("Alasan (opsional)").fill("Listrik padam");
  await expectAccessible(page);
  await extend.getByRole("button", { name: "Tambah Waktu" }).click();
  await expect(participant(page)).toContainText(/7[45] menit/);
  // Alur 3 (FE §19): timer siswa berubah tanpa muat ulang.
  await expect(student.getByRole("timer")).toHaveText(/^1:1[34]:/);
  await expect(
    student.getByText("Waktu ujian Anda ditambah 15 menit oleh pengawas."),
  ).toBeVisible();
  await expect(student.getByText("Alasan: Listrik padam")).toBeVisible();
  await expectAccessible(student);

  // Diblokir oleh lima pelanggaran, lalu dibuka: hitungannya mulai lagi dari 0.
  const warning = student.getByRole("alertdialog", { name: "Peringatan pelanggaran" });
  for (let strike = 1; strike <= 5; strike++) {
    await expect(student.getByText(`Soal 1 dari ${TOTAL}`)).toBeVisible();
    await student.evaluate("window.dispatchEvent(new Event('blur'))");
    await expect(participant(page)).toContainText(`${strike} dari 5 pelanggaran`, {
      timeout: 20_000,
    });
    if (strike === 5) break;
    await student.getByRole("button", { name: "Kembali" }).click();
    await expect(warning).toBeHidden();
  }
  await expectStatus(page, "Diblokir");
  await choose(page, "Buka Blokir");
  await page.getByRole("alertdialog").getByRole("button", { name: "Buka Blokir" }).click();
  await expectStatus(page, "Sedang Ujian");
  await expect(participant(page)).not.toContainText("pelanggaran");
  await expect(
    student.getByRole("alertdialog", { name: "Pengawas membuka blokir ujian Anda" }),
  ).toBeVisible();
  await expectAccessible(student);
  await resumeExam(student);

  await choose(page, "Paksa Kumpul");
  await expect(page.getByRole("alertdialog")).toBeVisible();
  await expectAccessible(page);
  await page.getByRole("alertdialog").getByRole("button", { name: "Paksa Kumpul" }).click();
  await expectStatus(page, "Selesai");
  expect(await menuItems(page)).toEqual(["Buka Kembali"]);
  await expect(student).toHaveURL(new RegExp(`/exam/${exam.id}/hasil$`));
  await expect(
    student.getByRole("alertdialog", { name: "Ujian dikumpulkan oleh pengawas" }),
  ).toBeVisible();
  await expectAccessible(student);

  await choose(page, "Buka Kembali");
  const reopen = page.getByRole("dialog", { name: `Buka kembali ujian ${SISWA_NAME}` });
  await reopen.getByRole("button", { name: "+5", exact: true }).click();
  await reopen.getByRole("button", { name: "Buka Kembali" }).click();
  await expectStatus(page, "Sedang Ujian");
  await expect(participant(page)).toContainText(/(79|80) menit/);
  await expect(
    student.getByRole("alertdialog", { name: "Pengawas membuka kembali ujian Anda" }),
  ).toBeVisible();
  await resumeExam(student);
  await expect(student.getByRole("timer")).toHaveText(/^1:1[789]:/);

  // Jawaban yang belum sampai di server dikirim sebelum siswa dikeluarkan (STU-06, STU-13).
  const saving = /\/answers\/.+$/;
  await student.route(saving, (route) => route.abort());
  await student.getByRole("radio").nth(1).click();
  await expect(student.getByText("Menyimpan…")).toBeVisible();
  await student.unroute(saving);
  const sent = student.waitForResponse(/\/answers\/sync$/);

  await choose(page, "Keluarkan");
  await page.getByRole("alertdialog").getByRole("button", { name: "Keluarkan" }).click();
  expect((await sent).status()).toBe(200);
  await expect(student.getByRole("alertdialog", { name: "Sesi berakhir" })).toContainText(
    "Anda dikeluarkan oleh pengawas.",
  );
  await student.getByRole("button", { name: "Masuk kembali" }).click();
  await expect(student).toHaveURL(/\/login$/);
  await expectStatus(page, "Belum Masuk", 70_000);
  expect(await menuItems(page)).toEqual(["Tambah Waktu"]);
  expect(loads()).toBe(0);
  await context.close();
});

// Alur 4 (FE §19).
test("tindakan massal: tambah waktu semua, buka semua blokir, paksa kumpul dari kartu Sedang Ujian (F2-04.2)", async ({
  browser,
  page,
  request,
}, info) => {
  test.setTimeout(180_000);
  const exam = await createExam(request, `E2E massal ${info.project.name} ${Date.now()}`);
  const loads = await openMonitoring(page, exam, ADMIN);
  const context = await deviceContext(browser, DEVICE_A);
  const student = await context.newPage();
  await login(student, SISWA);
  await enterExam(student, exam, "Mulai");
  await expectStatus(page, "Sedang Ujian");
  await expect(participant(page)).toContainText(/(59|60) menit/, { timeout: 20_000 });
  const bulk = page.getByRole("group", { name: "Tindakan untuk banyak siswa" });
  await expect(bulk.getByRole("button")).toHaveText(["Tambah Waktu Semua"]);

  await bulk.getByRole("button", { name: "Tambah Waktu Semua" }).click();
  const extend = page.getByRole("dialog", { name: "Tambah waktu semua siswa" });
  await extend.getByRole("button", { name: "+15" }).click();
  await expectAccessible(page);
  await extend.getByRole("button", { name: "Tambah Waktu" }).click();
  await expect(participant(page)).toContainText(/7[45] menit/);
  await expect(bulk.getByRole("button", { name: "Tambah Waktu Semua" })).toBeFocused();
  await expect(student.getByRole("timer")).toHaveText(/^1:1[34]:/);
  await expect(
    student.getByText("Waktu ujian Anda ditambah 15 menit oleh pengawas."),
  ).toBeVisible();

  const warning = student.getByRole("alertdialog", { name: "Peringatan pelanggaran" });
  for (let strike = 1; strike <= 5; strike++) {
    await expect(student.getByText(`Soal 1 dari ${TOTAL}`)).toBeVisible();
    await student.evaluate("window.dispatchEvent(new Event('blur'))");
    await expect(participant(page)).toContainText(`${strike} dari 5 pelanggaran`, {
      timeout: 20_000,
    });
    if (strike === 5) break;
    await student.getByRole("button", { name: "Kembali" }).click();
    await expect(warning).toBeHidden();
  }
  await expectStatus(page, "Diblokir");
  await bulk.getByRole("button", { name: "Buka Semua Blokir (1)" }).click();
  const unblock = page.getByRole("alertdialog", { name: "Buka semua blokir" });
  await expect(unblock.getByRole("listitem")).toContainText("5 dari 5 pelanggaran");
  await expect(unblock.getByText("1 dari 1 terpilih")).toBeVisible();
  await unblock.getByRole("checkbox", { name: /^Saya yakin/ }).click();
  await expectAccessible(page);
  await unblock.getByRole("button", { name: "Buka Blokir" }).click();
  await expect(unblock.getByText("Blokir 1 siswa dibuka.")).toBeVisible();
  await expectAccessible(page);
  await page.keyboard.press("Escape");
  await expect(unblock).toBeHidden();
  await expectStatus(page, "Sedang Ujian");
  await expect(card(page, "Total Peserta")).toBeFocused();
  await expect(
    student.getByRole("alertdialog", { name: "Pengawas membuka blokir ujian Anda" }),
  ).toBeVisible();
  await resumeExam(student);

  await card(page, "Sedang Ujian").click();
  await bulk.getByRole("button", { name: "Paksa Kumpul Massal" }).click();
  const submit = page.getByRole("alertdialog", { name: "Paksa kumpul banyak siswa" });
  await expect(submit.getByRole("listitem")).toContainText("0% terjawab");
  const confirm = submit.getByRole("button", { name: "Paksa Kumpul" });
  await expect(confirm).toBeDisabled();
  await submit.getByRole("searchbox").fill(SISWA_NAME);
  await submit.getByRole("checkbox", { name: "Pilih semua hasil (1)" }).click();
  await expect(confirm).toBeDisabled();
  await submit
    .getByRole("checkbox", { name: /^Saya yakin ingin mengakhiri ujian 1 siswa/ })
    .click();
  await expectAccessible(page);
  await confirm.click();
  await expect(submit.getByText("Ujian 1 siswa dikumpulkan.")).toBeVisible();
  await page.keyboard.press("Escape");
  await expectStatus(page, "Selesai");
  await expect(student).toHaveURL(new RegExp(`/exam/${exam.id}/hasil$`));
  await expect(
    student.getByRole("alertdialog", { name: "Ujian dikumpulkan oleh pengawas" }),
  ).toBeVisible();

  // Yang tidak dapat ditindak disebut namanya beserta alasannya.
  await bulk.getByRole("button", { name: "Tambah Waktu Semua" }).click();
  await extend.getByRole("button", { name: "+5", exact: true }).click();
  await extend.getByRole("button", { name: "Tambah Waktu" }).click();
  const skipped = page
    .getByRole("alertdialog", { name: "Tambah waktu semua siswa" })
    .getByRole("list", { name: "Data yang dilewati" });
  await expect(skipped).toContainText(SISWA_NAME);
  await expect(skipped).toContainText("Sudah selesai.");
  await expectAccessible(page);
  expect(loads()).toBe(0);
  await context.close();
});

test("Pengawas hanya melihat aksi yang diizinkan baginya (F2-03.5)", async ({
  browser,
  page,
  request,
}, info) => {
  const exam = await createExam(request, `E2E aksi pengawas ${info.project.name} ${Date.now()}`);
  await openMonitoring(page, exam, PENGAWAS);
  const context = await deviceContext(browser, DEVICE_A);
  const student = await context.newPage();
  await login(student, SISWA);
  await enterExam(student, exam, "Mulai");
  await expectStatus(page, "Sedang Ujian");
  expect(await menuItems(page)).toEqual(["Peringatkan", "Tambah Waktu"]);
  // Tanpa Buka Blokir dan Paksa Kumpul, juga di kartu *Sedang Ujian* (F2-04.2).
  await card(page, "Sedang Ujian").click();
  await expect(
    page.getByRole("group", { name: "Tindakan untuk banyak siswa" }).getByRole("button"),
  ).toHaveText(["Tambah Waktu Semua"]);
  await context.close();
});
