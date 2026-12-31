// ABAC-06 (PRD 3.5, ADR-0035): penugasan ujian, sesi, atau ruang hanya berlaku di sekitar jendela
// sesinya. Batas waktunya dihitung di Rust dari `tenant_settings`. Operator ke atas dan penugasan
// sekolah tidak dibatasi. Laporan Pelanggaran tetap terbuka bagi cabang kurikulum dan pembuat ujiannya.
@id("ABAC-06")
forbid (principal, action in Action::"proctoring_actions", resource)
when { !context.assignment_window_ok }
unless {
  action == Action::"violations:view" &&
    (context.granted_via_curriculum_branch ||
     (resource is Exam && resource.owner == principal))
};
