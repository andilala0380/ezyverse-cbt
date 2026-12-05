// Area per peran (FE §4): `/exam` untuk peran `siswa`, `/admin` untuk peran staf (Q-037).
export type TenantArea = "exam" | "admin";

export function areaOfRole(role: string): TenantArea {
  return role === "siswa" ? "exam" : "admin";
}
