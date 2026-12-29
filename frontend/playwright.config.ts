// E2E (FE §19): Playwright di Chromium dan WebKit terhadap stack dev nyata. Prasyarat:
// `make dev-up dev-migrate dev-seed dev-users`, lalu `make dev-api`; `pnpm dev` dijalankan otomatis.
// `accounts.spec.ts` (job import) dan `monitoring.spec.ts` (status *Sudah Masuk*, ADR-0024) juga
// membutuhkan ezcbt-worker. `exam-offline`, `anticheat`, `exam-media`, dan `monitoring` memakai siswa
// dan paket soal dari `dev/e2e/exam.sql` (bagian dari `make dev-users`).
// Satu worker berurutan: akun E2E dipakai bersama, dan login di satu proyek dapat mencabut sesi
// proyek lain (PRD AUTH-03).
import { defineConfig, devices } from "@playwright/test";

// Port sendiri, bukan 5173, agar tidak memakai server dev lain yang kebetulan berjalan.
const port = Number(process.env.E2E_PORT ?? 5180);
const baseURL = `http://localhost:${port}`;

export default defineConfig({
  testDir: "e2e",
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  retries: 0,
  reporter: [["list"]],
  timeout: 60_000,
  use: { baseURL, trace: "retain-on-failure", locale: "id-ID" },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: {
    command: `pnpm dev --port ${port} --strictPort`,
    url: baseURL,
    reuseExistingServer: false,
  },
});
