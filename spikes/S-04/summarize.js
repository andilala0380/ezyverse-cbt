// Ringkasan hasil uji S-04: node summarize.js results/<skenario>.jsonl ...
const fs = require("fs");
for (const f of process.argv.slice(2)) {
  console.log("== " + f);
  for (const l of fs.readFileSync(f, "utf8").trim().split("\n")) {
    const r = JSON.parse(l);
    if (r.note) { console.log(r.step.padEnd(26), r.note); continue; }
    console.log(r.step.padEnd(26), String(r.client + "/" + r.checksum).padEnd(13), String(r.op ?? "-").padEnd(9), String(r.key ?? "-").padEnd(17),
      r.ok ? "OK   " : "GAGAL", r.secs ?? "", r.mb_per_s ? r.mb_per_s + "MB/s" : "",
      r.sha256_match ?? r.all_ok ?? r.content_match ?? "", "hwm=" + Math.round(r.vmhwm_kb / 1024) + "MiB",
      r.error ? r.error.slice(0, 140) : "");
  }
}
