// Skenario 8 (S-06): login dengan X-Forwarded-For palsu; API harus mencatat IP klien sebenarnya
// (Q-053: entri paling kanan, yang ditambahkan proxy). Mencetak IP kontainer klien untuk dicocokkan
// dengan audit_logs.ip. Variabel: XFF_HOST, XFF_USER, XFF_PASSWORD.
import os from "node:os";

const ip = Object.values(os.networkInterfaces()).flat().find((i) => i.family === "IPv4" && !i.internal)?.address;
const r = await fetch(`https://${process.env.XFF_HOST}/api/v1/auth/login`, {
  method: "POST",
  headers: { "content-type": "application/json", "x-forwarded-for": "203.0.113.9" },
  body: JSON.stringify({ username: process.env.XFF_USER, password: process.env.XFF_PASSWORD, device_id: "s06-xff" }),
});
console.log(JSON.stringify({ at: new Date().toISOString(), host: process.env.XFF_HOST, clientIp: ip, spoofed: "203.0.113.9", status: r.status }));
