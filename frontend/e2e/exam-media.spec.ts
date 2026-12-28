// E2E media dan ukuran soal (F1-13.4; PRD STU-07, 08, 09; FV-04) terhadap server asli.
import { deflateSync } from "node:zlib";

import { type APIRequestContext, expect, type Page, test } from "@playwright/test";

import { asAdmin, createExam, createPackage, type Exam, startExam } from "./exam-support";
import { DEVICE_A, deviceContext, expectAccessible } from "./support";

/** PNG polos 40 × 20 piksel. */
function png(): Buffer {
  const crc = (data: Buffer) => {
    let value = ~0;
    for (const byte of data) {
      value ^= byte;
      for (let bit = 0; bit < 8; bit++) value = (value >>> 1) ^ (value & 1 ? 0xedb88320 : 0);
    }
    return ~value >>> 0;
  };
  const chunk = (type: string, body: Buffer) => {
    const data = Buffer.concat([Buffer.from(type), body]);
    const out = Buffer.alloc(data.length + 8);
    out.writeUInt32BE(body.length);
    data.copy(out, 4);
    out.writeUInt32BE(crc(data), data.length + 4);
    return out;
  };
  const header = Buffer.from([0, 0, 0, 40, 0, 0, 0, 20, 8, 2, 0, 0, 0]);
  const pixels = Buffer.alloc(20 * (1 + 40 * 3), 0x60);
  for (let row = 0; row < 20; row++) pixels[row * 121] = 0;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(pixels)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** WAV hening satu detik. */
function wav(): Buffer {
  const out = Buffer.alloc(44 + 8_000, 0x80);
  out.write("RIFF", 0);
  out.writeUInt32LE(out.length - 8, 4);
  out.write("WAVEfmt ", 8);
  out.writeUInt32LE(16, 16);
  out.writeUInt16LE(1, 20);
  out.writeUInt16LE(1, 22);
  out.writeUInt32LE(8_000, 24);
  out.writeUInt32LE(8_000, 28);
  out.writeUInt16LE(1, 32);
  out.writeUInt16LE(8, 34);
  out.write("data", 36);
  out.writeUInt32LE(8_000, 40);
  return out;
}

/** Tiga soal: teks, gambar di soal dan opsi, lalu audio. */
async function mediaExam(request: APIRequestContext, title: string): Promise<Exam> {
  const post = await asAdmin(request);
  const upload = async (name: string, mimeType: string, buffer: Buffer) => {
    const media = await post<{ id: string }>("media", {
      multipart: { file: { name, mimeType, buffer } },
    });
    return `media:${media.id}`;
  };
  const [first, second, sound] = [
    await upload("peta.png", "image/png", png()),
    await upload("opsi.png", "image/png", png()),
    await upload("dialog.wav", "audio/wav", wav()),
  ];
  const { id } = await createPackage(post, title);
  for (const [content, option] of [
    ["Soal tanpa gambar", "Pilihan A"],
    [`Perhatikan peta. ![Peta](${first})`, `![Opsi bergambar|80](${second})`],
    [`Dengarkan. ![Audio: Dialog](${sound})`, "Pilihan A"],
  ]) {
    await post(`question-packages/${id}/questions`, {
      data: {
        type: "multiple_choice",
        content,
        weight: 1,
        options: [
          { content: option, is_correct: true },
          { content: "Pilihan lain", is_correct: false },
        ],
      },
    });
  }
  return createExam(request, title, id);
}

/** Urutan soal diacak per peserta (STU-04), jadi soal dicari dari isinya. */
async function goTo(page: Page, text: string): Promise<void> {
  for (const number of [1, 2, 3]) {
    await page.getByRole("button", { name: new RegExp(`^Soal ${number},`) }).click();
    await expect(page.getByText(`Soal ${number} dari 3`)).toBeVisible();
    if (await page.getByText(text).isVisible()) return;
  }
  throw new Error(`soal tidak ditemukan: ${text}`);
}

const loaded = (page: Page, name: string) =>
  page
    .getByRole("img", { name })
    .evaluate((image) => (image as unknown as { naturalWidth: number }).naturalWidth);
const savedImages = (page: Page, participantCaches = "ezcbt-media-") =>
  page.evaluate<number>(
    `(async () => {
      let total = 0;
      for (const name of await caches.keys()) {
        if (name.startsWith("${participantCaches}")) total += (await (await caches.open(name)).keys()).length;
      }
      return total;
    })()`,
  );

test("gambar soal yang belum dibuka tetap tampil saat offline; audio dicoba lagi saat pulih", async ({
  browser,
  request,
}, info) => {
  const exam = await mediaExam(request, `E2E media ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await startExam(page, exam, 3);
  await goTo(page, "Soal tanpa gambar");
  await expect.poll(() => savedImages(page)).toBe(2);

  await context.setOffline(true);
  await goTo(page, "Perhatikan peta.");
  await expect.poll(() => loaded(page, "Peta")).toBe(40);
  expect(await loaded(page, "Opsi bergambar")).toBe(40);
  await expectAccessible(page);
  // Mode offline Playwright tidak berlaku untuk pemutar media di WebKit.
  if (info.project.name === "webkit") return context.close();
  await goTo(page, "Dengarkan.");
  await expect(page.getByText("Audio tidak tersedia")).toBeVisible();
  await expect(page.getByRole("button", { name: "Coba lagi" })).toBeVisible();
  await expectAccessible(page);
  await context.setOffline(false);
  await expect(page.locator("audio")).toHaveCount(1);
  await expect(page.getByText("Audio tidak tersedia")).toBeHidden();
  await context.close();
});

test("ukuran soal: hanya soal yang membesar, dan pilihannya diingat", async ({
  browser,
  request,
}, info) => {
  const exam = await createExam(request, `E2E zoom ${info.project.name} ${Date.now()}`);
  const context = await deviceContext(browser, DEVICE_A);
  const page = await context.newPage();
  await startExam(page, exam);
  const text = page.locator('[data-slot="markdown"] p').first();
  const height = async (of: typeof text) => (await of.boundingBox())?.height ?? 0;
  const header = page.getByRole("heading", { level: 1 });
  const [textBefore, headerBefore] = [await height(text), await height(header)];

  await page.getByRole("button", { name: "A+ Perbesar soal" }).click();
  for (let i = 0; i < 9; i++) await page.keyboard.press("Control+=");
  await expect(page.getByText("Ukuran soal 200%")).toBeAttached();
  await expect.poll(() => height(text)).toBeGreaterThan(textBefore * 1.8);
  expect(await height(header)).toBe(headerBefore);

  await text.hover();
  await page.keyboard.down("Control");
  await page.mouse.wheel(0, 100);
  await page.keyboard.up("Control");
  await expect(page.getByText("Ukuran soal 190%")).toBeAttached();
  expect(await page.evaluate<number>("visualViewport.scale")).toBe(1);
  expect(await page.evaluate<boolean>("document.documentElement.scrollWidth > innerWidth")).toBe(
    false,
  );
  await context.close();
});
