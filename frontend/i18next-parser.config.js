// Pemeriksa kunci i18n (FE §14): setiap kunci `t("…")` di kode harus ada di `id` dan `en`.
// `pnpm i18n:check` gagal bila katalog perlu diubah. Kunci dinamis (misalnya `errors.<code>`)
// tidak dihapus karena `keepRemoved`.
export default {
  locales: ["id", "en"],
  defaultNamespace: "common",
  namespaceSeparator: ".",
  keySeparator: ".",
  input: ["src/**/*.{ts,tsx}", "!src/**/*.test.{ts,tsx}", "!src/shared/types/**"],
  output: "src/shared/i18n/$LOCALE/$NAMESPACE.json",
  keepRemoved: true,
  createOldCatalogs: false,
  sort: true,
  indentation: 2,
  lineEnding: "lf",
  defaultValue: "",
  failOnWarnings: false,
};
