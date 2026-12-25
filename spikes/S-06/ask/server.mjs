// Prototipe pemeriksaan on_demand_tls.ask (S-06). BUKAN endpoint produksi: bentuk produksinya
// diusulkan di ADR-S06. 200 = boleh terbit, 404 = tolak.
// Aturan: host terdaftar di tenant_domains; subdomain hanya di bawah domain induk
// (PLATFORM_BASE_DOMAINS); domain kustom hanya bila verified_at terisi (PLT-07).
import http from "node:http";
import pg from "pg";

const pool = new pg.Pool({ connectionString: process.env.ASK_DATABASE_URL, max: 2 });
const bases = (process.env.ASK_BASE_DOMAINS ?? "").split(",").filter(Boolean);
const HOST_RE = /^(?=.{1,253}$)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}$/;
let asked = 0;

async function allowed(raw) {
  const host = String(raw ?? "").toLowerCase().replace(/\.$/, "");
  if (!HOST_RE.test(host)) return [false, "bentuk host"];
  // Tanpa prepared statement bernama (PgBouncer mode transaksi, ADR-S01): query teks biasa.
  const { rows } = await pool.query({
    text: "SELECT kind, verified_at IS NOT NULL AS verified FROM tenant_domains WHERE host = $1",
    values: [host],
  });
  if (rows.length === 0) return [false, "tidak terdaftar"];
  const { kind, verified } = rows[0];
  if (kind === "subdomain") {
    const under = bases.some((b) => host.endsWith("." + b));
    return under ? [true, "subdomain"] : [false, "subdomain di luar domain induk"];
  }
  return verified ? [true, "kustom terverifikasi"] : [false, "kustom belum terverifikasi"];
}

http
  .createServer(async (req, res) => {
    const url = new URL(req.url, "http://ask");
    if (url.pathname === "/stats") {
      res.writeHead(200, { "content-type": "application/json" });
      return res.end(JSON.stringify({ asked }));
    }
    if (url.pathname !== "/check") {
      res.writeHead(404);
      return res.end();
    }
    asked += 1;
    const domain = url.searchParams.get("domain");
    try {
      const [ok, why] = await allowed(domain);
      console.log(JSON.stringify({ at: new Date().toISOString(), domain, ok, why }));
      res.writeHead(ok ? 200 : 404);
      res.end();
    } catch (e) {
      console.error(JSON.stringify({ at: new Date().toISOString(), domain, error: String(e) }));
      res.writeHead(503);
      res.end();
    }
  })
  .listen(8080, () => console.log("ask siap :8080"));
