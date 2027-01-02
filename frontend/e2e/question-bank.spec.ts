// E2E bank soal (F1-15.3, F1-15.6, F1-06.2, F1-07.1; PRD QB-01, 04, 05, 08..13, 15; FE §19)
// terhadap server asli. Import membutuhkan ezcbt-worker; paket "Paket E2E Tanpa Kunci" berasal dari `dev/e2e/exam.sql`.
import { readFile } from "node:fs/promises";

import { expect, type Locator, type Page, test } from "@playwright/test";

import { docx, image, p } from "../src/features/question-bank/docx-import/fixtures/docx";
import { asAdmin, createExam, createPackage, startExam } from "./exam-support";
import { png, WEBP } from "./files";
import { ADMIN, DEVICE_A, deviceContext, expectAccessible, GURU, login, STAF } from "./support";

const unique = (name: string, browser: string) => `${name} ${browser} ${Date.now()}`;

/** Lewat menu, bukan `goto`: WebKit tidak menyimpan cookie `Secure` dari http://localhost. */
async function openPackage(page: Page, name: string): Promise<void> {
  await login(page, ADMIN);
  await page.getByRole("link", { name: "Bank Soal" }).click();
  await page.getByRole("searchbox").fill(name);
  await page.getByRole("link", { name, exact: true }).click();
  await expect(page.getByRole("heading", { name, level: 1 })).toBeVisible();
}

async function chooseType(page: Page, name: string): Promise<void> {
  await page.getByRole("combobox", { name: "Jenis soal" }).click();
  await page.getByRole("option", { name, exact: true }).click();
}

/** Menempel gambar seperti Ctrl+V dari hasil tangkapan layar. */
async function pasteImage(page: Page, area: Locator): Promise<void> {
  await area.focus();
  await page.evaluate(`{
    const bytes = Uint8Array.from(atob("${png().toString("base64")}"), (char) => char.charCodeAt(0));
    const data = new DataTransfer();
    data.items.add(new File([bytes], "image.png", { type: "image/png" }));
    const event = new Event("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(event, "clipboardData", { value: data });
    document.activeElement.dispatchEvent(event);
  }`);
}

const field = (page: Page, name: string) => page.getByRole("textbox", { name, exact: true });

async function saveAndAdd(page: Page, number: number): Promise<void> {
  await page.getByRole("button", { name: "Simpan & Tambah" }).click();
  await expect(page.getByText(`Soal ${number} disimpan.`)).toBeVisible();
  await expect(field(page, "Soal")).toHaveValue("");
}

test("gambar yang ditempel tersimpan, dan enam tipe soal dapat dibuat", async ({
  page,
  request,
  browserName,
}) => {
  const name = unique("Bank", browserName);
  await createPackage(await asAdmin(request), name);
  await openPackage(page, name);
  await expectAccessible(page);
  await page.getByRole("button", { name: "Tambah soal" }).click();

  const content = field(page, "Soal");
  await content.fill("Perhatikan peta. ");
  await content.press("End");
  await pasteImage(page, content);
  await expect(content).toHaveValue(/^Perhatikan peta\. !\[Gambar\|400\]\(media:[0-9a-f-]{36}\)$/);
  for (const [letter, text] of Object.entries({ A: "Utara", B: "Timur", C: "Barat", D: "Selatan" }))
    await field(page, `Pilihan ${letter}`).fill(text);
  await page.getByRole("radio", { name: "B adalah kunci" }).check();
  await page.getByRole("button", { name: "Pratinjau" }).click();
  const preview = page.getByRole("complementary", { name: "Pratinjau" });
  await expect(preview.getByRole("img", { name: "Gambar" })).toBeVisible();
  await expectAccessible(page);
  await preview.getByRole("button", { name: "Tutup pratinjau" }).click();
  await saveAndAdd(page, 1);

  await chooseType(page, "Pilihan Ganda Kompleks");
  await content.fill("Pilih bilangan genap.");
  for (const [letter, text] of Object.entries({ A: "2", B: "3", C: "4", D: "5" }))
    await field(page, `Pilihan ${letter}`).fill(text);
  await page.getByRole("checkbox", { name: "A adalah kunci" }).check();
  await page.getByRole("checkbox", { name: "C adalah kunci" }).check();
  await saveAndAdd(page, 2);

  await chooseType(page, "Benar/Salah");
  await content.fill("Air mendidih pada 100 derajat Celsius.");
  await page.getByRole("radio", { name: "A adalah kunci" }).check();
  await saveAndAdd(page, 3);

  await chooseType(page, "Benar/Salah Majemuk");
  await content.fill("Tentukan kebenaran tiap pernyataan.");
  const statements = page.getByRole("textbox", { name: /^Pernyataan \d+$/ });
  for (let index = 0; index < (await statements.count()); index++) {
    await statements.nth(index).fill(`Pernyataan nomor ${index + 1}`);
    await page
      .getByRole("radiogroup", { name: `Kunci pernyataan ${index + 1}` })
      .getByRole("radio", { name: index % 2 ? "Salah" : "Benar" })
      .check();
  }
  await saveAndAdd(page, 4);

  await chooseType(page, "Menjodohkan");
  await content.fill("Jodohkan negara dengan ibu kotanya.");
  const left = page.getByRole("textbox", { name: /^Pasangan \d+, kiri$/ });
  for (let index = 0; index < (await left.count()); index++) {
    await left.nth(index).fill(`Negara ${index + 1}`);
    await field(page, `Pasangan ${index + 1}, kanan`).fill(`Ibu kota ${index + 1}`);
  }
  await saveAndAdd(page, 5);

  await chooseType(page, "Uraian");
  await content.fill("Jelaskan daur air.");
  await field(page, "Pembahasan").fill("Rubrik: penguapan, pengembunan, hujan.");
  await page.getByRole("button", { name: "Simpan", exact: true }).click();

  // Kembali ke daftar; soal pertama dibuka lagi dari server beserta gambarnya.
  await expect(page.getByRole("table").getByRole("row")).toHaveCount(7);
  await page.getByRole("link", { name: "Ubah soal 1" }).click();
  await page.getByRole("button", { name: "Pratinjau" }).click();
  const image = preview.getByRole("img", { name: "Gambar" });
  await expect(image).toBeVisible();
  await expect
    .poll(() =>
      image.evaluate((node) => (node as unknown as { naturalWidth: number }).naturalWidth),
    )
    .toBeGreaterThan(0);
  await expect(page.getByRole("radio", { name: "B adalah kunci" })).toBeChecked();
});

test("soal tanpa kunci diberi badge dan banner, dan dapat disaring", async ({ page }) => {
  await openPackage(page, "Paket E2E Tanpa Kunci");
  const rows = page.getByRole("table").getByRole("row");
  await expect(rows).toHaveCount(3);
  await expect(page.getByText("1 soal belum memiliki kunci jawaban")).toBeVisible();
  await expectAccessible(page);
  await page.getByRole("button", { name: "Tampilkan soalnya" }).click();
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(1).getByText("Tanpa Kunci", { exact: true })).toBeVisible();
  await expect(page).toHaveURL(/key=missing/);
});

test("paket terkunci setelah siswa mulai, lalu salinannya dapat diubah", async ({
  page,
  browser,
  request,
  browserName,
}) => {
  const name = unique("Terkunci", browserName);
  const post = await asAdmin(request);
  const { id } = await createPackage(post, name);
  await post(`question-packages/${id}/questions`, {
    data: {
      type: "multiple_choice",
      content: "Satu tambah satu?",
      weight: 1,
      options: [
        { content: "2", is_correct: true },
        { content: "3", is_correct: false },
      ],
    },
  });
  const exam = await createExam(request, name, id);
  const student = await deviceContext(browser, DEVICE_A);
  await startExam(await student.newPage(), exam, 1);
  await student.close();

  await openPackage(page, name);
  await expect(page.getByText(/Paket ini terkunci/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Tambah soal" })).toHaveCount(0);
  await expectAccessible(page);
  await page.getByRole("link", { name: "Lihat soal 1" }).click();
  await expect(page.getByRole("heading", { name: "Soal 1", level: 1 })).toBeVisible();
  await expect(page.getByRole("button", { name: "Simpan", exact: true })).toHaveCount(0);
  await page.getByRole("link", { name: /Kembali ke/ }).click();
  // Halaman soal juga punya tombol *Salin Paket*; tunggu sampai halaman paket yang tampil.
  await expect(page.getByRole("heading", { name, level: 1 })).toBeVisible();
  await page.getByRole("button", { name: "Salin Paket" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Salin Paket" }).click();
  await expect(page.getByText(/Paket disalin dengan kode/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Tambah soal" })).toBeVisible();
});

test("templat Excel diimpor, dan duplikatnya dapat dilewati", async ({
  page,
  request,
  browserName,
}) => {
  const name = unique("Import", browserName);
  await createPackage(await asAdmin(request), name);
  await openPackage(page, name);
  const dialog = page.getByRole("dialog", { name: "Import soal" });
  await page.getByRole("button", { name: "Import soal" }).click();
  const download = page.waitForEvent("download");
  await dialog.getByRole("button", { name: "Unduh templat Excel" }).click();
  const template = await (await download).path();
  const upload = async () => {
    await dialog.getByLabel("Berkas").setInputFiles({
      name: "soal.xlsx",
      mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
      buffer: await readFile(template),
    });
    await dialog.getByRole("button", { name: "Import", exact: true }).click();
  };
  await upload();
  await expect(dialog.getByText("Tersimpan")).toBeVisible({ timeout: 20_000 });
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Tutup" }).first().click();
  const rows = page.getByRole("table").getByRole("row");
  await expect(rows).toHaveCount(7);

  await page.getByRole("button", { name: "Import soal" }).click();
  await upload();
  await expect(dialog.getByText(/^Soal 1: Sama persis dengan soal 1 di paket$/)).toBeVisible();
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Lewati Duplikat" }).click();
  await expect(dialog.getByText("Tersimpan")).toBeVisible({ timeout: 20_000 });
  await dialog.getByRole("button", { name: "Tutup" }).first().click();
  await expect(rows).toHaveCount(7);
});

test("soal Word bergambar diimpor setelah bagian yang tidak terbaca disetujui", async ({
  page,
  request,
  browserName,
}) => {
  const name = unique("Word", browserName);
  await createPackage(await asAdmin(request), name);
  await openPackage(page, name);
  const dialog = page.getByRole("dialog", { name: "Import soal" });
  const lines = ["A. Utara", "B. Timur", "Kunci: B", "2. Soal dengan satu pilihan", "A. Sendiri"];
  const buffer = Buffer.from(
    await docx([p("1. Perhatikan peta. ", image("r1", "Peta")), ...lines.map((line) => p(line))], {
      r1: { name: "peta.png", bytes: png() },
    }),
  );
  const upload = async () => {
    await page.getByRole("button", { name: "Import soal" }).click();
    await dialog.getByLabel("Berkas").setInputFiles({
      name: "soal.docx",
      mimeType: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
      buffer,
    });
    await dialog.getByRole("button", { name: "Import", exact: true }).click();
    await expect(dialog.getByText("2. Soal dengan satu pilihan A. Sendiri")).toBeVisible();
  };
  await upload();
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Impor yang Terbaca" }).click();
  await expect(dialog.getByText("Tersimpan")).toBeVisible({ timeout: 20_000 });
  await dialog.getByRole("button", { name: "Tutup" }).first().click();
  const rows = page.getByRole("table").getByRole("row");
  await expect(rows).toHaveCount(2);

  // Diimpor lagi: ID gambarnya baru dan diabaikan server saat membandingkan, jadi *Mirip* (QB-13).
  await upload();
  await dialog.getByRole("button", { name: "Impor yang Terbaca" }).click();
  await expect(dialog.getByText(/^Soal 1: Mirip dengan soal 1 di paket$/)).toBeVisible();
  await dialog.getByRole("button", { name: "Lewati Duplikat" }).click();
  await expect(dialog.getByText("Tersimpan")).toBeVisible({ timeout: 20_000 });
  await dialog.getByRole("button", { name: "Tutup" }).first().click();
  await expect(rows).toHaveCount(2);

  await page.getByRole("link", { name: "Ubah soal 1" }).click();
  await page.getByRole("button", { name: "Pratinjau" }).click();
  const preview = page.getByRole("complementary", { name: "Pratinjau" });
  await expect(preview.getByRole("img", { name: "Peta" })).toBeVisible();
});

test("templat Word yang diunduh dapat diimpor", async ({ page, request, browserName }) => {
  const name = unique("Templat Word", browserName);
  await createPackage(await asAdmin(request), name);
  await openPackage(page, name);
  const dialog = page.getByRole("dialog", { name: "Import soal" });
  await page.getByRole("button", { name: "Import soal" }).click();
  // Dialog dimuat setelah diklik; tanpa ditunggu, ia dapat muncul di tengah penilaian kontras.
  await expect(dialog).toBeVisible();
  await expectAccessible(page);
  const download = page.waitForEvent("download");
  await dialog.getByRole("button", { name: "Unduh templat Word" }).click();
  await dialog.getByLabel("Berkas").setInputFiles({
    name: "soal.docx",
    mimeType: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    buffer: await readFile(await (await download).path()),
  });
  await dialog.getByRole("button", { name: "Import", exact: true }).click();
  await expect(dialog.getByText("Tersimpan")).toBeVisible({ timeout: 20_000 });
  await dialog.getByRole("button", { name: "Tutup" }).first().click();
  await expect(page.getByRole("table").getByRole("row")).toHaveCount(7);
});

test("paket diekspor ke Word, lalu berkasnya diimpor ke paket lain", async ({
  page,
  request,
  browserName,
}) => {
  const post = await asAdmin(request);
  const source = await createPackage(post, unique("Asal", browserName));
  const target = unique("Tujuan", browserName);
  await createPackage(post, target);
  const media = await post<{ id: string }>("media", {
    multipart: { file: { name: "peta.webp", mimeType: "image/webp", buffer: WEBP } },
  });
  const add = (data: object) => post(`question-packages/${source.id}/questions`, { data });
  await add({
    type: "multiple_choice",
    // Tanpa penanda dari export, daftar ini terbaca sebagai opsi (Q-156).
    content: `Perhatikan peta. ![Peta|80](media:${media.id})\nA. Air itu basah\nB. Api itu dingin`,
    options: [
      { content: "Pertama", is_correct: false },
      { content: "Kedua", is_correct: true },
    ],
    weight: 2.5,
  });
  await add({
    type: "multiple_true_false",
    content: "Nilai pernyataan.",
    statements: [
      { content: "x = 2 bila x + 1 = 3", is_true: true },
      { content: "Bulan adalah planet", is_true: false },
    ],
  });

  await login(page, ADMIN);
  await page.getByRole("link", { name: "Bank Soal" }).click();
  await page.getByRole("searchbox").fill("Asal " + browserName);
  await page
    .getByRole("button", { name: /^Aksi untuk Asal/ })
    .first()
    .click();
  const download = page.waitForEvent("download");
  await page.getByRole("menuitem", { name: "Export ke Word" }).click();
  const file = await download;
  expect(file.suggestedFilename()).toMatch(/^Soal_.+\.docx$/);
  await expect(page.getByText(/^Soal_.+\.docx diunduh\.$/).first()).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Export ke Word" })).toHaveCount(0);
  await expectAccessible(page);

  await page.getByRole("searchbox").fill(target);
  await page.getByRole("link", { name: target, exact: true }).click();
  await expect(page.getByRole("heading", { name: target, level: 1 })).toBeVisible();
  await page.getByRole("button", { name: "Import soal" }).click();
  const dialog = page.getByRole("dialog", { name: "Import soal" });
  await dialog.getByLabel("Berkas").setInputFiles({
    name: "soal.docx",
    mimeType: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    buffer: await readFile(await file.path()),
  });
  await dialog.getByRole("button", { name: "Import", exact: true }).click();
  await expect(dialog.getByText("Tersimpan")).toBeVisible({ timeout: 20_000 });
  await dialog.getByRole("button", { name: "Tutup" }).first().click();
  const rows = page.getByRole("table").getByRole("row");
  await expect(rows).toHaveCount(3);
  await expect(rows.nth(1)).toContainText("Pilihan Ganda");
  await expect(rows.nth(1)).toContainText("2.5");
  await expect(rows.nth(2)).toContainText("Benar/Salah Majemuk");

  await page.getByRole("link", { name: "Ubah soal 1" }).click();
  await expect(field(page, "Soal")).toHaveValue(/A\. Air itu basah\s+B\. Api itu dingin$/);
  await expect(field(page, "Pilihan B")).toHaveValue("Kedua");
  await expect(page.getByRole("radio", { name: "B adalah kunci" })).toBeChecked();
  await page.getByRole("button", { name: "Pratinjau" }).click();
  const preview = page.getByRole("complementary", { name: "Pratinjau" });
  await expect(preview.getByRole("img", { name: "Peta" })).toBeVisible();
});

test("guru membagikan paket ke guru lain, lalu melepasnya", async ({
  page,
  browser,
  request,
  browserName,
}) => {
  const name = unique("Bagi", browserName);
  await createPackage(await asAdmin(request, GURU), name);
  await login(page, GURU);
  await page.getByRole("link", { name: "Bank Soal" }).click();
  await page.getByRole("searchbox").fill(name);
  const share = async () => {
    await page.getByRole("button", { name: `Aksi untuk ${name}` }).click();
    await page.getByRole("menuitem", { name: "Bagikan" }).click();
    return page.getByRole("dialog", { name: `Bagikan ${name}` });
  };
  let dialog = await share();
  const picker = dialog.getByRole("combobox", { name: "Tambah guru" });
  await picker.fill("e2e-");
  // Pemiliknya sendiri dan akun yang bukan guru tidak ditawarkan.
  const offered = page.getByRole("option");
  await expect(offered).toHaveCount(1);
  await offered.filter({ hasText: STAF }).click();
  await expect(picker).toHaveValue("");
  await expect(picker).toBeFocused();
  await expect(dialog.getByRole("combobox", { name: `Akses ${STAF}` })).toContainText("Lihat");
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Simpan" }).click();
  await expect(dialog).toHaveCount(0);

  // Sesi baru setiap kali: daftar di sesi yang sama boleh berumur 30 detik (FE §7.2).
  const asRecipient = async () => {
    const context = await deviceContext(browser, DEVICE_A);
    const other = await context.newPage();
    await login(other, STAF);
    await other.getByRole("link", { name: "Bank Soal" }).click();
    await other.getByRole("searchbox").fill(name);
    return other;
  };
  let other = await asRecipient();
  await other.getByRole("button", { name: `Aksi untuk ${name}` }).click();
  await expect(other.getByRole("menuitem", { name: "Export ke Word" })).toBeVisible();
  await expect(other.getByRole("menuitem", { name: "Bagikan" })).toHaveCount(0);
  await expect(other.getByRole("menuitem", { name: "Salin Paket" })).toHaveCount(0);
  await other.keyboard.press("Escape");
  await other.getByRole("link", { name, exact: true }).click();
  await expect(other.getByText(`Paket ini dibagikan oleh ${GURU}.`)).toBeVisible();
  await expect(other.getByRole("button", { name: "Tambah soal" })).toHaveCount(0);
  await other.context().close();

  dialog = await share();
  await dialog.getByRole("button", { name: `Lepas ${STAF}` }).click();
  await expect(dialog.getByText("Belum dibagikan kepada siapa pun.")).toBeVisible();
  await dialog.getByRole("button", { name: "Simpan" }).click();
  await expect(dialog).toHaveCount(0);
  other = await asRecipient();
  await expect(other.getByText("Tidak ada paket yang cocok dengan pencarian.")).toBeVisible();
  await other.context().close();
});

test("mengelola wacana dan memakainya di soal", async ({ page, request, browserName }) => {
  const name = unique("Wacana", browserName);
  await createPackage(await asAdmin(request), name);
  await openPackage(page, name);
  await page.getByRole("button", { name: "Tambah soal" }).click();
  await page.getByRole("button", { name: "Wacana baru" }).click();
  const dialog = page.getByRole("dialog", { name: "Wacana baru" });
  await dialog.getByRole("textbox", { name: "Judul" }).fill("Teks Banjir");
  const content = dialog.getByRole("textbox", { name: "Isi wacana" });
  await content.fill("Hujan turun semalaman. ");
  await pasteImage(page, content);
  await expect(content).toHaveValue(/media:/);
  await expectAccessible(page);
  await dialog.getByRole("button", { name: "Simpan wacana" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("combobox", { name: "Wacana" })).toHaveValue("Teks Banjir");
  await page.getByRole("link", { name: /Kembali ke/ }).click();
  await expect(page.getByRole("alertdialog")).toBeVisible();
});
