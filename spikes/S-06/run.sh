#!/usr/bin/env bash
# Spike S-06 (Q-141 opsi c, tahap a). Perintah:
#   ./run.sh setup              kunci TSIG + zona DNS + kata sandi NPM (.run/), data uji tenant_domains, npm install
#   ./run.sh up [ondemand|wildcard]   jalankan BIND, Pebble, ask, api, Caddy (Caddyfile pilihan), NPM
#   ./run.sh probe HOST[=ok|fail] …   handshake TLS + bootstrap lewat proxy (PROBE_IP = paksa alamat proxy)
#   ./run.sh wildcard-up              Caddy kedua (172.30.6.21) dengan Caddyfile.wildcard
#   ./run.sh soak HOST USER DETIK     uji WebSocket (password = DEV_USER_PASSWORD di dev/.env)
#   ./run.sh npm-add HOST             daftarkan host di NPM: sertifikat (HTTP-01) lalu proxy host
#   ./run.sh xff HOST USER            login dengan X-Forwarded-For palsu, lalu IP di audit_logs
#   ./run.sh sql "…"                  psql superuser di Postgres dev
#   ./run.sh down                     hentikan dan hapus kontainer/volume spike; hapus data uji
# Semua sertifikat dari Pebble. Data sintetis. Rahasia hanya di .run/ (diabaikan git) dan dev/.env.
set -euo pipefail
export MSYS_NO_PATHCONV=1
cd "$(dirname "$0")"
HERE=$(pwd -W 2>/dev/null || pwd)
TENANT_A=0193a000-0000-7000-8000-00000000a001
NET=ezcbt-s06_s06

envload() {
  set -a; . ../../dev/.env; set +a
  export ASK_DATABASE_URL="postgres://ezcbt_app:${DEV_DB_PASSWORD_APP}@pgbouncer:6432/ezcbt"
  export TSIG_SECRET=$(sed -n 's/.*secret "\(.*\)";/\1/p' .run/bind/tsig.key)
  export NPM_ADMIN_PASSWORD=$(cat .run/npm-admin-password)
  export CADDYFILE=${CADDYFILE:-Caddyfile.ondemand}
}

sql() { docker exec -i ezcbt-dev-postgres-1 psql -v ON_ERROR_STOP=1 -U postgres -d ezcbt -Atc "$1"; }

zone() { # nama, ip proxy Caddy, label host NPM
  cat <<Z
\$TTL 60
@ IN SOA ns1.$1. hostmaster.$1. ( 1 60 60 600 60 )
@ IN NS ns1.$1.
ns1 IN A 172.30.6.53
@ IN A 172.30.6.20
* IN A 172.30.6.20
$3 IN A 172.30.6.30
$3-baru IN A 172.30.6.30
wtest IN A 172.30.6.21
Z
}

client() { # node di jaringan spike, DNS = BIND, CA = akar Pebble
  docker run --rm -i --network "$NET" --dns 172.30.6.53 \
    -v "$HERE/client:/c:ro" -v "$HERE/.run:/run/s06:ro" -e NODE_EXTRA_CA_CERTS=/run/s06/pebble-root.pem \
    "$@"
}

case "${1:-}" in
setup)
  mkdir -p .run/bind results
  [ -f .run/bind/tsig.key ] || docker run --rm --entrypoint tsig-keygen internetsystemsconsortium/bind9:9.20 -a hmac-sha256 s06-key > .run/bind/tsig.key
  [ -f .run/npm-admin-password ] || head -c 24 /dev/urandom | base64 | tr -d '/+=' > .run/npm-admin-password
  cat > .run/bind/named.conf <<C
options { directory "/var/cache/bind"; recursion no; allow-query { any; }; listen-on { any; }; listen-on-v6 { none; }; dnssec-validation no; };
include "/etc/bind/tsig.key";
zone "goschool.id" { type primary; file "/etc/bind/db.goschool.id"; update-policy { grant s06-key zonesub TXT; }; };
zone "ezyverse.id" { type primary; file "/etc/bind/db.ezyverse.id"; update-policy { grant s06-key zonesub TXT; }; };
zone "sekolah-uji.sch.id" { type primary; file "/etc/bind/db.sekolah-uji.sch.id"; };
C
  rm -f .run/bind/*.jnl
  zone goschool.id x npm-a > .run/bind/db.goschool.id
  zone ezyverse.id x npm-c > .run/bind/db.ezyverse.id
  zone sekolah-uji.sch.id x npm > .run/bind/db.sekolah-uji.sch.id
  sql "INSERT INTO tenant_domains (host, tenant_id, kind, verified_at) VALUES
    ('sekolah-c.ezyverse.id', '$TENANT_A', 'subdomain', NULL),
    ('cbt.sekolah-uji.sch.id', '$TENANT_A', 'custom', now()),
    ('belum.sekolah-uji.sch.id', '$TENANT_A', 'custom', NULL),
    ('npm-a.goschool.id', '$TENANT_A', 'subdomain', NULL),
    ('npm-c.ezyverse.id', '$TENANT_A', 'subdomain', NULL),
    ('npm.sekolah-uji.sch.id', '$TENANT_A', 'custom', now()),
    ('wtest.goschool.id', '$TENANT_A', 'subdomain', NULL)
    ON CONFLICT (host) DO NOTHING"
  docker run --rm -v "$HERE/ask:/app" -w /app node:26 npm install --no-audit --no-fund --silent
  echo "setup selesai"
  ;;
up)
  envload
  case "${2:-ondemand}" in ondemand) export CADDYFILE=Caddyfile.ondemand ;; wildcard) export CADDYFILE=Caddyfile.wildcard ;; esac
  docker compose up -d --build --force-recreate bind pebble ask api caddy npm 2>&1 | tail -3
  # Akar Pebble berubah tiap Pebble dibuat ulang: ambil lagi untuk klien.
  for i in $(seq 1 30); do
    client --entrypoint curl node:26 -sfk https://pebble:15000/roots/0 > .run/pebble-root.pem && [ -s .run/pebble-root.pem ] && break
    sleep 1
  done
  echo "Caddyfile: $CADDYFILE; akar Pebble: $(openssl x509 -in .run/pebble-root.pem -noout -subject)"
  ;;
probe)
  shift
  client -e PROBE_IP="${PROBE_IP:-}" node:26 node /c/probe.mjs "$@"
  ;;
wildcard-up) # Caddy kedua (.21) dengan Caddyfile.wildcard, berdampingan dengan Caddy utama (.20)
  envload
  docker rm -f ezcbt-s06-caddy-w >/dev/null 2>&1 || true
  docker run -d --name ezcbt-s06-caddy-w --network "$NET" --ip 172.30.6.21 -e TSIG_SECRET="$TSIG_SECRET" \
    -v "$HERE/caddy/Caddyfile.wildcard:/etc/caddy/Caddyfile:ro" -v "$HERE/pebble/pebble.minica.pem:/s06/pebble.minica.pem:ro" \
    ezcbt-s06-caddy >/dev/null
  echo "caddy-w berjalan di 172.30.6.21"
  ;;
soak)
  envload
  client -e WS_HOST="$2" -e WS_USER="$3" -e WS_PASSWORD="$DEV_USER_PASSWORD" -e WS_DURATION_S="$4" -e WS_CONNS="${WS_CONNS:-3}" \
    node:26 node /c/ws-soak.mjs
  ;;
npm-add)
  envload
  client -e H="$2" -e P="$NPM_ADMIN_PASSWORD" node:26 node --input-type=module -e '
    const api = "http://172.30.6.30:81/api";
    const j = async (r) => { const b = await r.json(); if (!r.ok) throw new Error(r.status + " " + JSON.stringify(b)); return b; };
    const { token } = await j(await fetch(api + "/tokens", { method: "POST", headers: { "content-type": "application/json" },
      body: JSON.stringify({ identity: "admin@s06.example", secret: process.env.P }) }));
    const h = { "content-type": "application/json", authorization: "Bearer " + token };
    const t0 = Date.now();
    const cert = await j(await fetch(api + "/nginx/certificates", { method: "POST", headers: h,
      body: JSON.stringify({ provider: "letsencrypt", nice_name: process.env.H, domain_names: [process.env.H], meta: { dns_challenge: false, key_type: "ecdsa" } }) }));
    const t1 = Date.now();
    const ph = await j(await fetch(api + "/nginx/proxy-hosts", { method: "POST", headers: h,
      body: JSON.stringify({ domain_names: [process.env.H], forward_scheme: "http", forward_host: "172.30.6.12", forward_port: 8080,
        certificate_id: cert.id, ssl_forced: true, allow_websocket_upgrade: true, http2_support: false, hsts_enabled: false,
        block_exploits: false, caching_enabled: false, access_list_id: 0, advanced_config: "", locations: [], meta: {} }) }));
    const t2 = Date.now();
    console.log(JSON.stringify({ at: new Date().toISOString(), host: process.env.H, certId: cert.id, proxyHostId: ph.id, certMs: t1 - t0, proxyHostMs: t2 - t1 }));
  '
  ;;
xff)
  envload
  client -e XFF_HOST="$2" -e XFF_USER="$3" -e XFF_PASSWORD="$DEV_USER_PASSWORD" node:26 node /c/xff.mjs
  sql "SELECT 'audit_ip=' || host(ip) FROM audit_logs WHERE action = 'auth:login' ORDER BY created_at DESC LIMIT 1"
  ;;
dns-reload) # zona dibuat ulang dari setup; BIND dibuat ulang (Pebble tetap, akar tidak berubah)
  envload
  docker compose up -d --force-recreate --no-deps bind 2>&1 | tail -1
  ;;
sql) sql "$2" ;;
down)
  envload || true
  docker rm -f ezcbt-s06-caddy-w >/dev/null 2>&1 || true
  docker compose down -v --remove-orphans
  sql "DELETE FROM tenant_domains WHERE host IN ('sekolah-c.ezyverse.id','cbt.sekolah-uji.sch.id','belum.sekolah-uji.sch.id','baru.sekolah-uji.sch.id','npm-a.goschool.id','npm-c.ezyverse.id','npm.sekolah-uji.sch.id','npm-baru.sekolah-uji.sch.id','wtest.goschool.id','mati.sekolah-uji.sch.id')"
  ;;
*) sed -n 2,10p "$0"; exit 2 ;;
esac
