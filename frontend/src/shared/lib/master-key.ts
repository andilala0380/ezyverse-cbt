/**
 * Kunci query daftar utuh data master (`["master", "classes"]`, …). Dipakai bersama oleh halaman
 * Data Master dan fitur yang memilih dari daftar yang sama, sehingga perubahan di satu halaman
 * langsung terlihat di halaman lain.
 */
export const masterListKey = <K extends string>(kind: K) => ["master", kind] as const;
