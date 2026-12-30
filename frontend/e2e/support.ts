// Bantuan E2E: akun sintetis `dev/e2e/users.sql`, perangkat tetap per konteks, dan pemeriksaan axe.
import { readFileSync } from "node:fs";

import AxeBuilder from "@axe-core/playwright";
import { expect, type Browser, type BrowserContext, type Page } from "@playwright/test";

export const SISWA = "e2e-siswa";
/**
 * Siswa di kelas sendiri, tanpa ujian selain yang dibuat `device-requests.spec.ts`: perangkat `SISWA`
 * terkunci selama ujiannya berjalan (AUTH-04).
 */
export const SISWA_B = "e2e-siswa-b";
export const STAF = "e2e-staf";
export const ADMIN = "e2e-admin";
export const GURU = "e2e-guru";
/** Memantau ujian tanpa melihat bank soal, sehingga tanpa kunci (ADR-0027). */
export const PENGAWAS = "e2e-pengawas";

/** ID perangkat sintetis (format `gocbt_device_id`, FE §8). */
export const DEVICE_A = "e2e0000000000000000000000000000a";
export const DEVICE_B = "e2e0000000000000000000000000000b";
export const DEVICE_C = "e2e0000000000000000000000000000c";

/** Password akun E2E: `DEV_USER_PASSWORD` dari lingkungan atau dari `dev/.env` (dibuat `up.sh`). */
export function devPassword(): string {
  const fromEnv = process.env.DEV_USER_PASSWORD;
  if (fromEnv) return fromEnv;
  const env = readFileSync(new URL("../../dev/.env", import.meta.url), "utf8");
  const match = /^DEV_USER_PASSWORD=(.+)$/m.exec(env);
  if (!match?.[1]) throw new Error("DEV_USER_PASSWORD tidak ada; jalankan make dev-up dev-users");
  return match[1].trim();
}

/** Konteks browser baru dengan `gocbt_device_id` tertentu. */
export async function deviceContext(browser: Browser, deviceId: string): Promise<BrowserContext> {
  const context = await browser.newContext();
  await context.addInitScript((id) => localStorage.setItem("gocbt_device_id", id), deviceId);
  return context;
}

/**
 * Selesai saat aplikasi mengirim ping pertamanya, yang mencatat perangkat ini sebagai terhubung.
 * Dipanggil sebelum masuk. Soket Vite dilewati: ping-nya baru dikirim setelah 30 detik.
 */
export async function deviceConnected(page: Page): Promise<void> {
  const socket = await page.waitForEvent("websocket", (opened) => /[?&]ticket=/.test(opened.url()));
  await socket.waitForEvent("framesent");
}

export async function login(page: Page, username: string): Promise<void> {
  await page.goto("/login");
  await page.getByLabel("Username").fill(username);
  await page.getByLabel("Password", { exact: true }).fill(devPassword());
  await page.getByRole("button", { name: "Masuk" }).click();
}

/** Tidak ada pelanggaran WCAG 2.2 AA yang terdeteksi axe (FE §15, §19). */
export async function expectAccessible(page: Page): Promise<void> {
  // Kontras dinilai pada warna akhir, bukan di tengah animasi dialog atau transisi tombol. Animasi
  // yang berulang terus (pemuatan) tidak ditunggu; yang dibatalkan dianggap selesai.
  await page.evaluate(`Promise.allSettled(
    document
      .getAnimations()
      .filter((animation) => Number.isFinite(animation.effect?.getComputedTiming().endTime))
      .map((animation) => animation.finished),
  )`);
  const results = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .analyze();
  const found = results.violations.map(
    (v) => `${v.id}: ${v.nodes.map((node) => node.target.join(" ")).join(", ")}`,
  );
  expect(found).toEqual([]);
}
