# Suite otorisasi (`tests/authz`)

Uji izin per rute (BE §9.9, §18; Q-078, Q-079). Setiap entri registri rute
(`api::routing::RouteTable`) wajib punya kasus di `CASES` pada [`routes.rs`](routes.rs):

- `public`: dilayani tanpa access token.
- `authenticated`: tanpa token 401 `token_expired`; dengan token sah 2xx.
- `perm(x)`: tanpa token 401; matriks peran sistem PRD 3.2 × rute — pemegang `x` 2xx, selain itu
  403 `forbidden` dengan `details.permission = x` dan satu baris `authz_decision_logs` (`deny`).

Suite dikompilasi sebagai modul binary uji E2E `ezcbt-api`
(`bins/ezcbt-api/tests/e2e/main.rs`) agar memakai composition root dan lingkungan uji yang sama
(Postgres dan Dragonfly lewat testcontainers):

```sh
cargo test -p ezcbt-api --test e2e authz
```

Rute tanpa deklarasi akses ditolak `cargo xtask check-routes` di CI.
