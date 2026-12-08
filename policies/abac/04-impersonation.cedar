// ABAC-04 (PRD 3.5, Q-067): saat impersonasi, ekspor data, buka password Kartu Login, ubah kontrol
// akses, dan hapus data ditolak.
@id("ABAC-04")
forbid (principal, action in [Action::"exports:create", Action::"credentials:decrypt",
                              Action::"access:manage", Action::"data_deletes"], resource)
when { principal.impersonating };
