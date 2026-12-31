// Laporan Pelanggaran (PRD AUD-01; Q-175, Q-176) terhadap server asli: kejadian siswa dan pengawas
// tampil dalam satu daftar, dan berkas Excel-nya berisi baris yang sama setelah disaring.
import { readFile } from "node:fs/promises";

import { expect, test, type Browser, type Page } from "@playwright/test";
import JSZip from "jszip";

import {
  asAdmin,
  createExam,
  KELAS_B,
  openMonitoring,
  releaseStudentB,
  SISWA_B_NAME,
  type Exam,
} from "./exam-support";
import { ADMIN, DEVICE_A, devPassword, expectAccessible, PENGAWAS, SISWA_B } from "./support";

const DATA_COLUMNS = ["C", "F", "G", "H"];
let exam: Exam;

test.beforeEach(async ({ request }, info) => {
  const title = `E2E laporan ${info.project.name} ${Date.now()}`;
  exam = await createExam(request, title, undefined, false, KELAS_B);
});

test.afterEach(async ({ request }) => releaseStudentB(request, exam));

/** `e2e-siswa-b` mulai ujian lalu melanggar dua kali, langsung lewat API. Mengembalikan ID peserta. */
async function misbehave(browser: Browser): Promise<string> {
  const { request } = await browser.newContext();
  const post = async (path: string, data: object, headers = {}) => {
    const response = await request.post(`/api/v1/${path}`, { data, headers });
    expect(response.ok(), await response.text()).toBe(true);
    return (await response.json()) as Record<string, string>;
  };
  const { access_token } = await post("auth/login", {
    username: SISWA_B,
    password: devPassword(),
    device_id: DEVICE_A,
  });
  const as = { Authorization: `Bearer ${access_token}` };
  const started = await post(`student/exams/${exam.id}/start`, { token: exam.token }, as);
  for (const type of ["tab_hidden", "fullscreen_exit"]) {
    const event = { client_event_id: crypto.randomUUID(), occurred_at: new Date().toISOString() };
    await post(`student/exams/${exam.id}/violations`, { ...event, type }, as);
  }
  return started.participant_id ?? "";
}

/** Nama, jenis, keterangan, dan pelaku tiap baris data berkas `.xlsx`. */
async function sheetRows(path: string): Promise<string[][]> {
  const zip = await JSZip.loadAsync(await readFile(path));
  const part = async (name: string) => (await zip.file(name)?.async("string")) ?? "";
  const plain = (xml: string) =>
    xml
      .replace(/<[^>]+>/g, "")
      .replaceAll("&lt;", "<")
      .replaceAll("&gt;", ">")
      .replaceAll("&amp;", "&");
  const shared = [...(await part("xl/sharedStrings.xml")).matchAll(/<si>(.*?)<\/si>/gs)].map(
    ([, text]) => plain(text ?? ""),
  );
  const rows = [...(await part("xl/worksheets/sheet1.xml")).matchAll(/<row .*?<\/row>/gs)];
  // Judul, waktu cetak, dan kepala kolom; baris kosong tidak ditulis.
  return rows.slice(3).map(([row]) => {
    const cells = new Map(
      [...row.matchAll(/<c r="([A-Z]+)\d+"[^>]*t="s"[^>]*><v>(\d+)<\/v>/g)].map(
        ([, column, index]) => [column, shared[Number(index)]],
      ),
    );
    return DATA_COLUMNS.map((column) => cells.get(column) ?? "–");
  });
}

/** Kolom yang sama dari tabel di layar. */
async function tableRows(page: Page): Promise<string[][]> {
  const rows = await page
    .getByRole("row")
    .filter({ has: page.getByRole("cell") })
    .all();
  return Promise.all(
    rows.map(async (row) => {
      const [, student = "", ...rest] = await row.getByRole("cell").allTextContents();
      const [name = student] = await row.getByRole("button").allTextContents();
      return [name, ...rest.slice(0, 3)];
    }),
  );
}

async function openReport(page: Page, username: string): Promise<void> {
  await openMonitoring(page, exam, username, SISWA_B_NAME);
  await page.getByRole("link", { name: "Laporan Pelanggaran" }).click();
  await expect(page.getByRole("heading", { name: "Laporan Pelanggaran" })).toBeVisible();
  await expect(page.getByText(exam.title)).toBeVisible();
}

async function exportRows(page: Page): Promise<string[][]> {
  const download = page.waitForEvent("download");
  await page.getByRole("button", { name: "Ekspor Excel" }).click();
  const file = await download;
  expect(file.suggestedFilename()).toMatch(/^Laporan_Pelanggaran_E2E_laporan_\w+\.xlsx$/);
  return sheetRows(await file.path());
}

test("daftar dan Excel berisi kejadian yang sama, juga setelah disaring; Pengawas tidak mengekspor", async ({
  browser,
  page,
  request,
}) => {
  const participant = await misbehave(browser);
  const headers = { "Idempotency-Key": crypto.randomUUID() };
  const post = await asAdmin(request);
  await post(`exams/${exam.id}/extend-time`, {
    data: { all: true, minutes: 10, reason: "Listrik padam <1 jam" },
    headers,
  });
  await post(`exams/${exam.id}/participants/${participant}/force-submit`, { data: {} });

  await openReport(page, ADMIN);
  const table = page.getByRole("table");
  await expect(table).toContainText("Ujian dikumpulkan paksa");
  const listed = await tableRows(page);
  expect(listed.map(([, kind]) => kind)).toEqual([
    "Pelanggaran",
    "Pelanggaran",
    "Tambah Waktu",
    "Paksa Kumpul",
  ]);
  expect(await exportRows(page)).toEqual(listed);
  await expectAccessible(page);

  await page.getByRole("button", { name: "Pelanggaran", exact: true }).click();
  await expect(table).not.toContainText("Paksa Kumpul");
  await page
    .getByRole("button", { name: `Tampilkan kejadian ${SISWA_B_NAME} saja` })
    .first()
    .click();
  await expect(page.getByRole("combobox", { name: "Saring peserta" })).toHaveValue(SISWA_B_NAME);
  const filtered = await tableRows(page);
  expect(filtered).toEqual(listed.slice(0, 2));
  expect(await exportRows(page)).toEqual(filtered);

  const proctor = await (await browser.newContext()).newPage();
  await openReport(proctor, PENGAWAS);
  await expect(proctor.getByRole("table")).toContainText("Keluar dari layar penuh");
  await expect(proctor.getByRole("button", { name: "Ekspor Excel" })).toHaveCount(0);
});
