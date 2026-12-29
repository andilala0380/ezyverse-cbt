// Berkas sintetis untuk E2E.
import { deflateSync } from "node:zlib";

/** PNG polos 40 × 20 piksel. */
export function png(): Buffer {
  const crc = (data: Buffer) => {
    let value = ~0;
    for (const byte of data) {
      value ^= byte;
      for (let bit = 0; bit < 8; bit++) value = (value >>> 1) ^ (value & 1 ? 0xedb88320 : 0);
    }
    return ~value >>> 0;
  };
  const chunk = (type: string, body: Buffer) => {
    const data = Buffer.concat([Buffer.from(type), body]);
    const out = Buffer.alloc(data.length + 8);
    out.writeUInt32BE(body.length);
    data.copy(out, 4);
    out.writeUInt32BE(crc(data), data.length + 4);
    return out;
  };
  const header = Buffer.from([0, 0, 0, 40, 0, 0, 0, 20, 8, 2, 0, 0, 0]);
  const pixels = Buffer.alloc(20 * (1 + 40 * 3), 0x60);
  for (let row = 0; row < 20; row++) pixels[row * 121] = 0;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(pixels)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** WebP 1 × 1 piksel. */
export const WEBP = Buffer.from(
  "UklGRiIAAABXRUJQVlA4IBYAAAAwAQCdASoBAAEADsD+JaQAA3AAAAAA",
  "base64",
);
