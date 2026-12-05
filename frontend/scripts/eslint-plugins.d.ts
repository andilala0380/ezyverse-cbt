// eslint-plugin-jsx-a11y 6.x tidak membawa deklarasi tipe; hanya bagian yang dipakai eslint.config.js.
declare module "eslint-plugin-jsx-a11y" {
  import type { Linter } from "eslint";

  const plugin: { flatConfigs: Record<"recommended" | "strict", Linter.Config> };
  export default plugin;
}
