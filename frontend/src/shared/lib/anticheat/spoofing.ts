// Mengenali ekstensi yang memalsukan fokus ("Always Active Window", "Always Visible"): untuk
// menyembunyikan siswa yang meninggalkan halaman, API ini harus diganti (AC-04). Porting v1.6
// (`focusSpoofing.ts`, commit bddbeec).

/**
 * Nama API browser yang sudah diganti. Kode fungsi dibaca lewat `Function.prototype.toString` milik
 * iframe baru, sehingga `toString` yang ikut diganti di halaman ini tidak dapat menyembunyikannya.
 */
export function findSpoofedApis(): string[] {
  const found = new Set<string>();
  let frame: HTMLIFrameElement | null = null;
  try {
    // Dipanggil lewat `call` di bawah.
    // eslint-disable-next-line @typescript-eslint/unbound-method
    let toSource = Function.prototype.toString;
    try {
      frame = document.createElement("iframe");
      frame.style.display = "none";
      document.documentElement.appendChild(frame);
      const view = frame.contentWindow as (Window & typeof globalThis) | null;
      if (view) toSource = view.Function.prototype.toString;
    } catch {
      // Iframe tidak diizinkan: pakai `toString` halaman ini.
    }
    const isNative = (value: unknown) =>
      typeof value === "function" && /\{\s*\[native code\]\s*\}\s*$/.test(toSource.call(value));
    const descriptor = (target: object, name: string) =>
      Object.getOwnPropertyDescriptor(target, name);

    const add = descriptor(EventTarget.prototype, "addEventListener")?.value as unknown;
    if (!isNative(add)) found.add("addEventListener");
    const hasFocus = descriptor(Document.prototype, "hasFocus")?.value as unknown;
    if (!isNative(hasFocus)) found.add("document.hasFocus");
    for (const name of ["hidden", "visibilityState"]) {
      const get = descriptor(Document.prototype, name)?.get;
      if (get && !isNative(get)) found.add(`document.${name}`);
    }
    // Diganti di objeknya langsung, bukan di prototipe.
    for (const name of ["hidden", "visibilityState", "hasFocus", "addEventListener"]) {
      if (Object.hasOwn(document, name)) found.add(`document.${name}`);
    }
    if (Object.hasOwn(window, "addEventListener")) found.add("window.addEventListener");
    for (const name of ["onblur", "onfocus"]) {
      const own = descriptor(window, name);
      if ((own?.get && !isNative(own.get)) || (own?.set && !isNative(own.set))) {
        found.add(`window.${name}`);
      }
    }
  } finally {
    frame?.remove();
  }
  return [...found];
}
