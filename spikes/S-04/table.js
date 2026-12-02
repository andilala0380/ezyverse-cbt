// Tabel ringkas uji 1–2 per skenario dan klien: node table.js > results/tabel-streaming.md
const fs = require("fs");
const scenarios = ["garage-2n", "garage-2n-dangerous", "garage-3n", "seaweedfs-2n", "seaweedfs-3n"];
const clients = [["aws", "default"], ["aws", "required"], ["rusts3", "-"]];
console.log("| Skenario | Klien | Upload MB/s | Memori puncak upload (MiB) | SHA-256 cocok | Unduh MB/s | 3 range benar |");
console.log("| --- | --- | --- | --- | --- | --- | --- |");
for (const s of scenarios) {
  const rows = fs.readFileSync(`results/${s}.jsonl`, "utf8").split(/\r?\n/).filter((l) => l.trim()).map(JSON.parse);
  for (const [client, checksum] of clients) {
    const find = (step) => rows.find((r) => r.step === step && r.client === client && r.checksum === checksum && r.key?.startsWith("big-"));
    const u = find("upload"), v = find("verify"), g = find("range");
    const label = client === "aws" ? `aws-sdk-s3 (checksum ${checksum})` : "rust-s3";
    console.log(`| ${s} | ${label} | ${u.ok ? u.mb_per_s : "gagal"} | ${Math.round(u.vmhwm_kb / 1024)} | ${v.sha256_match ? "ya" : "tidak"} | ${v.mb_per_s} | ${g.all_ok ? "ya" : "tidak"} |`);
  }
}
