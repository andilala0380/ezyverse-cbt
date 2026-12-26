// E2E F1-15.2: halaman Siswa dan Guru & Staf terhadap backend dev nyata, termasuk ezcbt-worker
// untuk job import. Setiap jalan memakai nama unik dan menghapus data buatannya.
import { Buffer } from "node:buffer";

import { expect, test, type Browser, type Page } from "@playwright/test";
import JSZip from "jszip";

import { ADMIN, DEVICE_A, deviceContext, expectAccessible, login } from "./support";

const run = Date.now().toString(36);

/** Berkas `.xlsx` terkecil: satu sheet dengan teks inline. */
async function xlsx(rows: string[][]): Promise<Buffer> {
  const zip = new JSZip();
  const ns = "http://schemas.openxmlformats.org";
  zip.file(
    "[Content_Types].xml",
    `<Types xmlns="${ns}/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`,
  );
  zip.file(
    "_rels/.rels",
    `<Relationships xmlns="${ns}/package/2006/relationships"><Relationship Id="rId1" Type="${ns}/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
  );
  zip.file(
    "xl/workbook.xml",
    `<workbook xmlns="${ns}/spreadsheetml/2006/main" xmlns:r="${ns}/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>`,
  );
  zip.file(
    "xl/_rels/workbook.xml.rels",
    `<Relationships xmlns="${ns}/package/2006/relationships"><Relationship Id="rId1" Type="${ns}/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`,
  );
  const cells = rows
    .map(
      (row, r) =>
        `<row r="${r + 1}">${row
          .map(
            (text, c) =>
              `<c r="${String.fromCharCode(65 + c)}${r + 1}" t="inlineStr"><is><t>${text}</t></is></c>`,
          )
          .join("")}</row>`,
    )
    .join("");
  zip.file(
    "xl/worksheets/sheet1.xml",
    `<worksheet xmlns="${ns}/spreadsheetml/2006/main"><sheetData>${cells}</sheetData></worksheet>`,
  );
  return zip.generateAsync({ type: "nodebuffer" });
}

async function openAdmin(browser: Browser, link: string): Promise<Page> {
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await login(page, ADMIN);
  await expect(page).toHaveURL(/\/admin$/);
  await page.getByRole("link", { name: link, exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: link })).toBeVisible();
  return page;
}

/** Hapus semua akun hasil pencarian `run` lewat aksi massal. */
async function deleteAll(page: Page, total: number): Promise<void> {
  await page.getByRole("searchbox").fill(run);
  await expect(page.getByRole("row")).toHaveCount(total + 1);
  await page.getByRole("button", { name: "Pilih Banyak" }).click();
  await page.getByRole("checkbox", { name: `Pilih semua hasil (${total})` }).click();
  await page.getByRole("button", { name: "Hapus", exact: true }).click();
  const dialog = page.getByRole("alertdialog", { name: `Hapus ${total} akun?` });
  await dialog.getByRole("checkbox").click();
  await dialog.getByRole("button", { name: "Hapus" }).click();
  const result = page.getByRole("alertdialog", { name: "Hasil aksi" });
  await expect(result.getByText(`${total} berhasil, 0 dilewati.`)).toBeVisible();
  await result.getByRole("button", { name: "Tutup" }).last().click();
}

/** Buka tab Data Master dan tunggu isinya, bukan isi tab sebelumnya. */
async function openTab(page: Page, tab: string): Promise<void> {
  await page.getByRole("tab", { name: tab }).click();
  await expect(page.getByRole("tabpanel", { name: tab }).getByRole("table")).toBeVisible();
}

/** Hapus satu data master buatan tes. */
async function deleteMaster(page: Page, tab: string, name: string): Promise<void> {
  await openTab(page, tab);
  await page.getByRole("searchbox").fill(name);
  await page.getByRole("row", { name }).getByRole("button").click();
  await page.getByRole("menuitem", { name: "Hapus" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Hapus" }).click();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
}

test("siswa: tambah dengan ruang baru, import Excel, lalu hapus massal", async ({ browser }) => {
  const page = await openAdmin(browser, "Siswa");
  const room = `Ruang ${run}`;
  const kelas = `E2E-${run}`.toUpperCase();

  // Kelas dibuat di Data Master lebih dulu; hanya sesi dan ruang yang dapat diketik di form siswa.
  await page.getByRole("link", { name: "Data Master" }).click();
  await openTab(page, "Kelas");
  await page.getByRole("button", { name: "Tambah", exact: true }).click();
  await page.getByLabel(/Kode/).fill(kelas);
  await page.getByLabel(/Tingkat/).fill("10");
  await page.getByRole("button", { name: "Simpan" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByRole("link", { name: "Siswa", exact: true }).click();
  await expectAccessible(page);

  await page.getByRole("button", { name: "Tambah siswa" }).click();
  const form = page.getByRole("dialog", { name: "Tambah siswa" });
  await form.getByLabel("Nama", { exact: true }).fill("Siswa Uji Satu");
  await form.getByLabel("Username").fill(`${run}-1`);
  await form.getByLabel("Kelas").fill(kelas);
  await page.getByRole("option", { name: kelas }).click();
  await form.getByLabel("Ruang").fill(room);
  await page.getByRole("option", { name: `Gunakan "${room}"` }).click();
  await expectAccessible(page);
  await form.getByRole("button", { name: "Simpan" }).click();
  await expect(form).toHaveCount(0);
  await page.getByRole("searchbox").fill(run);
  await expect(page.getByRole("row", { name: `${run}-1` })).toContainText(room);

  await page.getByRole("button", { name: "Import Excel" }).click();
  const dialog = page.getByRole("dialog", { name: "Import siswa dari Excel" });
  await dialog.getByLabel("Berkas", { exact: true }).setInputFiles({
    name: "siswa.xlsx",
    mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    buffer: await xlsx([
      ["username", "nama", "kelas", "ruang"],
      [`${run}-2`, "Siswa Uji Dua", kelas, room],
      [`${run}-3`, "Siswa Uji Tiga", "TIDAK-ADA", ""],
    ]),
  });
  await dialog.getByRole("button", { name: "Import", exact: true }).click();
  await expect(dialog.getByText("Import selesai: 2 dari 2 diproses.")).toBeVisible({
    timeout: 30_000,
  });
  await expect(dialog.getByRole("row", { name: /3 kelas Isian tidak valid/ })).toBeVisible();
  // Tombol utama yang sedang disorot tetikus punya kontras lebih rendah (warna hover bersama);
  // tunggu transisi warnanya selesai setelah tetikus digeser.
  await page.mouse.move(0, 0);
  await expect(() => expectAccessible(page)).toPass({ timeout: 5_000 });
  await dialog.getByRole("button", { name: "Tutup" }).last().click();
  await expect(page.getByRole("row", { name: `${run}-2` })).toContainText(room);

  await deleteAll(page, 2);
  await page.getByRole("link", { name: "Data Master" }).click();
  await deleteMaster(page, "Kelas", kelas);
  await deleteMaster(page, "Ruang", room);
  await page.context().close();
});

test("guru: password buatan server tampil sekali, lalu akun dihapus", async ({ browser }) => {
  const page = await openAdmin(browser, "Guru & Staf");
  await expectAccessible(page);
  await page.getByRole("button", { name: "Tambah akun" }).click();
  const form = page.getByRole("dialog");
  await form.getByLabel("Nama").fill("Guru Uji");
  await form.getByLabel("Username").fill(`${run}-guru`);
  await form.getByRole("combobox", { name: "Peran" }).click();
  await page.getByRole("option", { name: "Guru", exact: true }).click();
  await expectAccessible(page);
  await form.getByRole("button", { name: "Simpan" }).click();
  const generated = page.getByRole("alertdialog", { name: "Simpan password ini" });
  await expect(generated.getByText(`${run}-guru`)).toBeVisible();
  await generated.getByRole("button", { name: "Selesai" }).click();
  await deleteAll(page, 1);
  await page.context().close();
});
