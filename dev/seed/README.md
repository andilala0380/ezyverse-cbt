File `*.sql` di folder ini dijalankan `make dev-seed` berurutan nama ke database dev `ezcbt`.
Hanya data sintetis. Seed 2 tenant ditambahkan di F0-05 (Q-016). Setelah file SQL, `make dev-seed`
menambah pengguna platform sintetis (Q-103) lewat `ezcbt-migrator platform-user add`: `platform-super1`
dan `platform-super2` (Super Admin) serta `platform-support` (Support), dengan password
`DEV_USER_PASSWORD` di `dev/.env`. Mereka masuk lewat host `PLATFORM_CONSOLE_HOST` (`admin.goschool.id`).

## Akun E2E frontend (F0-24)

`make dev-users` membuat akun sintetis `e2e-siswa`, `e2e-siswa-b`, `e2e-staf`, `e2e-guru`, `e2e-pengawas`, dan `e2e-admin` (peran akun
`admin_sekolah`, untuk Kontrol Akses) di tenant sekolah-a dari
`dev/e2e/users.sql`. Password-nya `DEV_USER_PASSWORD` di `dev/.env` (dibuat acak oleh `make dev-up`);
hanya hash argon2id yang masuk database. Urutan menjalankan E2E Playwright:

```sh
make dev-up dev-migrate dev-seed dev-users
make dev-api                         # ezcbt-api di 127.0.0.1:8080
pnpm --dir frontend exec playwright install chromium webkit   # sekali
pnpm --dir frontend e2e              # menjalankan pnpm dev di port 5180 dengan proxy /api dan /ws
```

Port API lain lewat `EZCBT_DEV_API_URL`, host tenant lain lewat `EZCBT_DEV_TENANT_HOST`, port Vite
lewat `E2E_PORT`.
