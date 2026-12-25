// Probe TLS + bootstrap per host lewat proxy (S-06). Argumen: host[=harapan] …, harapan "ok" | "fail".
// DNS kontainer menunjuk ke BIND tiruan, jadi host diarahkan ke proxy yang diuji; PROBE_IP memaksa
// alamat proxy (SNI dan Host tetap nama host). CA tepercaya: akar Pebble. Keluaran: satu baris JSON per host.
import tls from "node:tls";
import https from "node:https";
import fs from "node:fs";

const ca = fs.readFileSync(process.env.NODE_EXTRA_CA_CERTS);
const timeoutMs = Number(process.env.PROBE_TIMEOUT_MS ?? 60000);
const forcedIp = process.env.PROBE_IP || null;

function handshake(host) {
  return new Promise((resolve) => {
    const t0 = performance.now();
    const sock = tls.connect({ host: forcedIp ?? host, port: 443, servername: host, ca, ALPNProtocols: ["http/1.1"] });
    const done = (r) => {
      sock.destroy();
      resolve({ ms: Math.round(performance.now() - t0), ...r });
    };
    sock.setTimeout(timeoutMs, () => done({ ok: false, error: "timeout" }));
    sock.once("secureConnect", () => {
      const c = sock.getPeerCertificate(false);
      done({
        ok: sock.authorized,
        authError: sock.authorizationError ?? null,
        issuer: c.issuer?.CN ?? null,
        san: c.subjectaltname ?? null,
        notBefore: c.valid_from,
        notAfter: c.valid_to,
        serial: c.serialNumber,
      });
    });
    sock.once("error", (e) => done({ ok: false, error: e.code ?? e.message }));
  });
}

function bootstrap(host) {
  return new Promise((resolve) => {
    const req = https.get(
      { host: forcedIp ?? host, servername: host, headers: { host }, path: "/api/v1/bootstrap", ca, timeout: timeoutMs },
      (res) => {
        let body = "";
        res.on("data", (d) => (body += d));
        res.on("end", () => {
          let j = null;
          try { j = JSON.parse(body); } catch {}
          resolve({ status: res.statusCode, kind: j?.kind ?? null, tenant: j?.tenant?.name ?? null });
        });
      },
    );
    req.on("error", (e) => resolve({ error: String(e.code ?? e.message) }));
  });
}

let failed = 0;
for (const arg of process.argv.slice(2)) {
  const [host, expect = "ok"] = arg.split("=");
  const tlsResult = await handshake(host);
  const boot = tlsResult.ok ? await bootstrap(host) : null;
  const pass = (expect === "ok") === tlsResult.ok;
  if (!pass) failed += 1;
  console.log(JSON.stringify({ at: new Date().toISOString(), host, via: forcedIp, expect, pass, tls: tlsResult, bootstrap: boot }));
}
process.exit(failed ? 1 : 0);
