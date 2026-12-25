// Uji WebSocket lewat proxy (S-06): login → tiket → wss://HOST/ws, ping aplikasi tiap 15 detik
// (BE §11.7; server menutup koneksi diam setelah 45 detik). Tiap 60 detik frame `subscribe` ke topik
// tak dikenal dikirim; server membalas galat, jadi perjalanan dua arah lewat proxy terukur (RTT).
// Koneksi yang putus dicatat lalu disambung ulang. Waktu diukur dengan jam dinding dalam langkah
// ≤ 1 detik dan lompatan jam terbesar dilaporkan, agar host yang tertidur terlihat.
//
// Variabel: WS_HOST, WS_USER, WS_PASSWORD (dari dev/.env, tidak dicatat), WS_CONNS (3), WS_DURATION_S (3600).
const host = process.env.WS_HOST;
const user = process.env.WS_USER;
const password = process.env.WS_PASSWORD;
const conns = Number(process.env.WS_CONNS ?? 3);
const durationS = Number(process.env.WS_DURATION_S ?? 3600);
let ending = false;
const log = (o) => ending || console.log(JSON.stringify({ at: new Date().toISOString(), host, ...o }));

async function login() {
  const r = await fetch(`https://${host}/api/v1/auth/login`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ username: user, password, device_id: `s06-${process.pid}`, device_label: "S-06 soak" }),
  });
  if (!r.ok) throw new Error(`login ${r.status} ${await r.text()}`);
  return (await r.json()).access_token;
}

let token = await login();

async function ticket() {
  let r = await fetch(`https://${host}/api/v1/ws/ticket`, { method: "POST", headers: { authorization: `Bearer ${token}` } });
  if (r.status === 401) {
    token = await login();
    r = await fetch(`https://${host}/api/v1/ws/ticket`, { method: "POST", headers: { authorization: `Bearer ${token}` } });
  }
  if (!r.ok) throw new Error(`ticket ${r.status} ${await r.text()}`);
  return (await r.json()).ticket;
}

const stats = Array.from({ length: conns }, (_, i) => ({
  id: i, opens: 0, closes: [], msgs: 0, rtts: [], ws: null, pendingProbe: null, connectedMs: 0, openedAt: null,
}));

async function open(s) {
  const t = await ticket();
  const ws = new WebSocket(`wss://${host}/ws?ticket=${t}`);
  s.ws = ws;
  ws.addEventListener("open", () => {
    s.opens += 1;
    s.openedAt = Date.now();
    log({ ev: "open", conn: s.id, opens: s.opens });
  });
  ws.addEventListener("message", (e) => {
    s.msgs += 1;
    if (s.pendingProbe !== null && String(e.data).includes("s06-probe")) {
      s.rtts.push(Date.now() - s.pendingProbe);
      s.pendingProbe = null;
    }
  });
  ws.addEventListener("close", (e) => {
    if (s.openedAt) s.connectedMs += Date.now() - s.openedAt;
    s.openedAt = null;
    s.closes.push({ at: new Date().toISOString(), code: e.code, reason: e.reason });
    log({ ev: "close", conn: s.id, code: e.code, reason: e.reason });
    s.ws = null;
  });
  ws.addEventListener("error", (e) => log({ ev: "error", conn: s.id, error: String(e.message ?? e.type) }));
}

for (const s of stats) await open(s);

const start = Date.now();
let last = start;
let maxJumpMs = 0;
let tick = 0;
while (Date.now() - start < durationS * 1000) {
  await new Promise((r) => setTimeout(r, 1000));
  const now = Date.now();
  maxJumpMs = Math.max(maxJumpMs, now - last - 1000);
  last = now;
  tick += 1;
  for (const s of stats) {
    if (s.ws === null) {
      await open(s).catch((e) => log({ ev: "reopen_failed", conn: s.id, error: String(e.message) }));
      continue;
    }
    if (s.ws.readyState !== WebSocket.OPEN) continue;
    if (tick % 15 === 0) s.ws.send(JSON.stringify({ type: "ping" }));
    if (tick % 60 === 0) {
      s.pendingProbe = Date.now();
      s.ws.send(JSON.stringify({ type: "subscribe", topic: "s06-probe" }));
    }
  }
  if (tick % 300 === 0) {
    log({ ev: "progress", elapsedS: Math.round((now - start) / 1000), maxJumpMs, closes: stats.map((s) => s.closes.length) });
  }
}

const end = Date.now();
const summary = stats.map((s) => {
  if (s.openedAt) s.connectedMs += end - s.openedAt;
  const r = [...s.rtts].sort((a, b) => a - b);
  const pct = (p) => (r.length ? r[Math.min(r.length - 1, Math.floor((p / 100) * r.length))] : null);
  return {
    conn: s.id, opens: s.opens, closes: s.closes, msgs: s.msgs, probes: r.length,
    rttP50: pct(50), rttP99: pct(99), rttMax: r.at(-1) ?? null,
    connectedS: Math.round(s.connectedMs / 1000),
  };
});
log({ ev: "summary", durationS: Math.round((end - start) / 1000), maxJumpMs, conns: summary });
ending = true;
for (const s of stats) s.ws?.close(1000, "selesai");
const clean = summary.every((s) => s.closes.length === 0 && s.opens === 1) && maxJumpMs < 5000;
setTimeout(() => process.exit(clean ? 0 : 1), 500);
