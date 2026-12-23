// Waktu server di klien (FE §11.2): `offset = server_now − Date.now()`, lalu `now() + offset`.
// Jam perangkat yang diubah tidak memengaruhi keputusan yang bergantung pada waktu.

/** Selisih milidetik antara jam server (`server_now`) dan jam perangkat saat respons diterima. */
export function serverOffset(serverNow: string, deviceNow: number = Date.now()): number {
  const server = Date.parse(serverNow);
  return Number.isNaN(server) ? 0 : server - deviceNow;
}

/** Perkiraan waktu server sekarang (milidetik epoch). */
export function serverNow(offset: number, deviceNow: number = Date.now()): number {
  return deviceNow + offset;
}
