/** Mengunduh `blob` sebagai berkas bernama `name`. */
export function downloadBlob(name: string, blob: Blob): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  // Unduhan sudah mengambil isinya setelah giliran ini selesai.
  setTimeout(() => URL.revokeObjectURL(url), 0);
}
