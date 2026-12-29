// Tindakan yang ditawarkan di satu paket (Q-125, Q-135, Q-154). Hanya untuk tampilan; server
// memeriksa setiap permintaan. Paket milik orang lain yang tidak dibagikan kepada pengguna hanya
// terlihat oleh cabang kurikulum, yang boleh mengubahnya.
import type { QuestionPackage } from "./api";

export interface PackageAccess {
  /** Ubah nama dan atur berbagi; tetap boleh saat terkunci. */
  manage: boolean;
  remove: boolean;
  /** Tambah dan ubah soal serta wacana. */
  edit: boolean;
  removeQuestions: boolean;
  copy: boolean;
  /** Paket guru lain yang hanya dibagikan kepada pengguna. */
  shared: boolean;
}

export function packageAccess(
  pkg: Pick<QuestionPackage, "owner_id" | "shares" | "locked">,
  userId: string | undefined,
  can: (permission: string) => boolean,
): PackageAccess {
  const share =
    pkg.owner_id === userId ? undefined : pkg.shares.find((item) => item.user_id === userId);
  const own = share === undefined;
  const update = own && can("questions:update");
  return {
    manage: update,
    remove: own && can("questions:delete"),
    edit: update && can("questions:create") && !pkg.locked,
    removeQuestions: own && can("questions:delete") && !pkg.locked,
    copy: can("questions:create") && (own || share.mode === "copy"),
    shared: !own,
  };
}
