// Kartu notifikasi staf (PRD 6.9): pelanggaran beruntun disuntikkan ke sambungan realtime asli, karena
// 200 siswa tidak bisa dijalankan di sini.
import { expect, test, type WebSocketRoute } from "@playwright/test";

import { ADMIN, expectAccessible, login } from "./support";

const TOTAL = 200;
/** Seluruh gelombang selesai sebelum 10 detik, jeda bunyi berikutnya. */
const WAVE_MS = 9_500;

/** Menghitung bunyi dan jumlah kartu terbanyak yang pernah tampil bersamaan. */
const OBSERVE = `
  window.chimes = 0;
  window.mostCards = 0;
  window.AudioContext = function () {
    window.chimes += 1;
    throw new Error("tanpa suara di tes");
  };
  new MutationObserver(() => {
    const shown = document.querySelectorAll('ul[aria-label="Pelanggaran"] > li').length;
    window.mostCards = Math.max(window.mostCards, shown);
  }).observe(document, { childList: true, subtree: true });
`;

const violation = (index: number) =>
  JSON.stringify({
    type: "violation",
    topic: "staff",
    seq: null,
    data: {
      exam_id: "0193a000-0000-7000-8000-00000000e2e0",
      participant_id: `peserta-${index}`,
      student_id: `siswa-${index}`,
      student_name: `Siswa Ke-${index}`,
      class_name: "X-1",
      exam_title: "PAS Matematika",
      type: "tab_hidden",
      strikes: 1,
      strike_limit: 5,
      // Dua siswa pertama diblokir.
      blocked: index < 2,
    },
  });

test("200 pelanggaran dalam 10 detik: paling banyak 4 kartu, bunyi sekali, halaman tetap dipakai", async ({
  page,
}) => {
  let socket: WebSocketRoute | undefined;
  await page.routeWebSocket(/\/ws\?ticket=/, (route) => {
    route.connectToServer();
    socket = route;
  });
  await page.addInitScript(OBSERVE);
  await login(page, ADMIN);
  await expect(page).toHaveURL(/\/admin$/);
  await expect.poll(() => socket !== undefined).toBe(true);

  // Halaman tujuan dimuat dulu, agar yang dinilai kartunya, bukan pemuatan pertama server dev.
  const students = page.getByRole("link", { name: "Siswa", exact: true });
  await students.click();
  await expect(page.getByRole("searchbox").first()).toBeVisible();
  const dashboard = page.getByRole("link", { name: "Dasbor", exact: true });
  await dashboard.click();
  await expect(page).toHaveURL(/\/admin$/);

  const start = Date.now();
  let sent = 0;
  const wave = new Promise<void>((done) => {
    const timer = setInterval(() => {
      const due = Math.min(TOTAL, Math.ceil(((Date.now() - start) / WAVE_MS) * TOTAL));
      while (sent < due) socket?.send(violation(sent++));
      if (sent === TOTAL) {
        clearInterval(timer);
        done();
      }
    }, 20);
  });
  const cards = page.getByRole("list", { name: "Pelanggaran" }).getByRole("listitem");
  await expect(cards).toHaveCount(4);
  // Berpindah halaman dan mengetik terus selama gelombang.
  let rounds = 0;
  while (sent < TOTAL) {
    await students.click();
    const search = page.getByRole("searchbox").first();
    await search.fill(`tidak ada siswa ${rounds}`);
    await expect(search).toHaveValue(`tidak ada siswa ${rounds}`);
    await dashboard.click();
    await expect(page).toHaveURL(/\/admin$/);
    rounds += 1;
  }
  expect(rounds).toBeGreaterThan(4);
  await wave;

  await expect(cards.filter({ hasText: "Ujian diblokir." })).toHaveCount(2);
  await expect(page.getByText(/^\+\d+ lainnya$/)).toBeVisible();
  // Yang tidak diblokir tertutup sendiri.
  await expect(cards).toHaveCount(2, { timeout: 15_000 });
  expect(await page.evaluate("window.mostCards")).toBe(4);
  expect(await page.evaluate("window.chimes")).toBe(1);
  await expectAccessible(page);
  await page.getByRole("button", { name: "Tutup semua" }).click();
  await expect(cards).toHaveCount(0);
});
