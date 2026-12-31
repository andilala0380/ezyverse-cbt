// ABAC-07 (PRD 3.5, ADR-0035; opsional): pemilik paket soal tidak mengawasi ujian yang memakai
// paketnya. Operator ke atas tidak dibatasi. Laporan Pelanggaran tetap terbuka bagi cabang kurikulum
// dan pembuat ujiannya.
@id("ABAC-07")
forbid (principal, action in Action::"proctoring_actions", resource)
when { context.conflict_of_interest && !context.granted_via_admin_branch }
unless {
  action == Action::"violations:view" &&
    (context.granted_via_curriculum_branch ||
     (resource is Exam && resource.owner == principal))
};
