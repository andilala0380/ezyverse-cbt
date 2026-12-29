// E2E detail jawaban peserta (F2-02.4; PRD PRC-02; ADR-0027) terhadap server asli: siswa menjawab enam
// tipe soal, lalu Admin Sekolah melihat kuncinya dan Pengawas tidak.
import { type APIRequestContext, expect, type Locator, type Page, test } from "@playwright/test";

import {
  asAdmin,
  createExam,
  createPackage,
  type Exam,
  openMonitoring,
  SISWA_NAME,
  startExam,
} from "./exam-support";
import { png } from "./files";
import { ADMIN, DEVICE_A, deviceContext, expectAccessible, PENGAWAS } from "./support";

test.use({ actionTimeout: 15_000 });

const options = (key: string[]) =>
  ["Satu", "Dua", "Tiga"].map((content) => ({ content, is_correct: key.includes(content) }));

/** Judul setiap soal, cara siswa menjawabnya, dan hasil yang diharapkan. */
const QUESTIONS: Record<
  string,
  { body: object; answer: (page: Page) => Promise<void>; result: string }
> = {
  "Butir pilihan ganda": {
    body: { type: "multiple_choice", options: options(["Dua"]) },
    answer: (page) => page.getByRole("radio", { name: /Dua$/ }).click(),
    result: "Benar",
  },
  "Butir kompleks": {
    body: { type: "complex_multiple_choice", options: options(["Satu", "Tiga"]) },
    answer: (page) => page.getByRole("checkbox", { name: /Satu$/ }).click(),
    result: "Benar sebagian",
  },
  "Butir benar salah": {
    body: {
      type: "true_false",
      options: [
        { content: "Benar", is_correct: true },
        { content: "Salah", is_correct: false },
      ],
    },
    answer: (page) => page.getByRole("radio", { name: /Salah$/ }).click(),
    result: "Salah",
  },
  "Butir pernyataan": {
    body: {
      type: "multiple_true_false",
      statements: [
        { content: "Pernyataan satu", is_true: true },
        { content: "Pernyataan dua", is_true: false },
      ],
    },
    answer: (page) =>
      page
        .getByRole("radiogroup", { name: "Pernyataan satu" })
        .getByRole("radio", { name: "Benar" })
        .click(),
    result: "Benar sebagian",
  },
  "Butir menjodohkan": {
    body: {
      type: "matching",
      pairs: [
        { left_content: "Jakarta", right_content: "DKI" },
        { left_content: "Bandung", right_content: "Jawa Barat" },
      ],
    },
    answer: async (page) => {
      for (const [left, right] of [
        ["Jakarta", "DKI"],
        ["Bandung", "Jawa Barat"],
      ] as const) {
        const select = page.getByRole("combobox", { name: left });
        const labels = await select.locator("option").allTextContents();
        await select.selectOption({ label: labels.find((label) => label.endsWith(right)) ?? "" });
      }
    },
    result: "Benar",
  },
  "Butir uraian": {
    body: { type: "essay" },
    answer: (page) => page.getByRole("textbox").fill("Karena air menguap."),
    result: "Perlu dinilai",
  },
};
const TITLES = Object.keys(QUESTIONS);
const COUNT = TITLES.length;

/** Soal dan opsinya diacak; soal pilihan ganda berwacana, bergambar, dan berumus. */
async function sixKindExam(request: APIRequestContext, title: string): Promise<Exam> {
  const post = await asAdmin(request);
  const { id: image } = await post<{ id: string }>("media", {
    multipart: { file: { name: "peta.png", mimeType: "image/png", buffer: png() } },
  });
  const { id } = await createPackage(post, title);
  const passage = await post<{ id: string }>("passages", {
    data: { package_id: id, title: "Wacana siklus air", content: "Air laut menguap." },
  });
  for (const [name, { body }] of Object.entries(QUESTIONS)) {
    const rich = name === TITLES[0];
    await post(`question-packages/${id}/questions`, {
      data: {
        ...body,
        weight: 1,
        content: rich ? `${name} $x^2$ ![Peta](media:${image})` : name,
        passage_id: rich ? passage.id : null,
      },
    });
  }
  return createExam(request, title, id, true);
}

/** Menjawab semua soal; mengembalikan judulnya menurut urutan siswa ini (STU-04). */
async function answer(page: Page): Promise<string[]> {
  const order: string[] = [];
  for (let number = 1; number <= COUNT; number++) {
    await page.getByRole("button", { name: new RegExp(`^Soal ${number},`) }).click();
    await expect(page.getByText(`Soal ${number} dari ${COUNT}`)).toBeVisible();
    const shown = page.getByText(/^Butir /);
    const text = (await shown.first().textContent()) ?? "";
    const title = TITLES.find((name) => text.startsWith(name));
    if (!title) throw new Error(`soal tidak dikenal: ${text}`);
    order.push(title);
    await QUESTIONS[title]?.answer(page);
  }
  await expect(page.getByText("Semua jawaban tersimpan")).toBeVisible({ timeout: 15_000 });
  return order;
}

/** Membuka dialog, lalu memeriksa urutan, isi, dan hasil setiap soal. */
async function openAnswers(page: Page, order: string[]): Promise<Locator> {
  await page.getByRole("button", { name: `Jawaban ${SISWA_NAME}` }).click();
  const dialog = page.getByRole("dialog", { name: `Jawaban ${SISWA_NAME}` });
  for (const [index, title] of order.entries()) {
    const article = dialog.getByRole("article", { name: `Soal ${index + 1}` });
    await expect(article).toContainText(title);
    await expect(article).toContainText(QUESTIONS[title]?.result ?? "");
  }
  await expect(dialog.getByText("Karena air menguap.")).toBeVisible();
  await expect(dialog.getByText("Air laut menguap.")).toBeVisible();
  await expect(dialog.locator(".katex").first()).toBeVisible();
  const image = dialog.getByRole("img", { name: "Peta" });
  await image.scrollIntoViewIfNeeded();
  await expect
    .poll(() =>
      image.evaluate((node) => (node as unknown as { naturalWidth: number }).naturalWidth),
    )
    .toBeGreaterThan(0);
  // Kontras baru dapat dinilai setelah dialog selesai memudar masuk.
  await expect(dialog).toHaveCSS("opacity", "1");
  await expectAccessible(page);
  return dialog;
}

test("jawaban enam tipe soal menurut urutan siswa; kunci bagi admin, tidak bagi pengawas", async ({
  browser,
  page,
  request,
}, info) => {
  test.setTimeout(120_000);
  const exam = await sixKindExam(request, `E2E jawaban ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const student = await context.newPage();
  await startExam(student, exam, COUNT);
  const order = await answer(student);

  await openMonitoring(page, exam, ADMIN);
  const dialog = await openAnswers(page, order);
  const choice = dialog.getByRole("article", {
    name: `Soal ${order.indexOf(TITLES[0] ?? "") + 1}`,
  });
  await expect(choice.getByRole("listitem").filter({ hasText: "Dua" })).toContainText(
    /Jawaban siswa\s*Kunci/,
  );
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(page.getByRole("button", { name: `Jawaban ${SISWA_NAME}` })).toBeFocused();

  const other = await browser.newContext();
  const proctor = await other.newPage();
  await openMonitoring(proctor, exam, PENGAWAS);
  await expect(await openAnswers(proctor, order)).not.toContainText("Kunci");
  await other.close();
  await context.close();
});
