// ABAC-05 (PRD 3.5, ADR-0034): saat `assigned_only`, aksi pengawasan butuh penugasan di ujian, sesi,
// atau ruang itu. Operator ke atas tidak dibatasi. Sesi impersonasi hanya memegang izin baca. Laporan
// Pelanggaran tetap terbuka bagi cabang kurikulum dan bagi pembuat ujiannya.
@id("ABAC-05")
forbid (principal, action in Action::"proctoring_actions", resource)
when { context.proctor_scope == "assigned_only"
       && !context.granted_via_admin_branch
       && !context.grant_scope_kinds.containsAny(["exam", "exam_session", "exam_room"]) }
unless {
  principal.impersonating ||
  (action == Action::"violations:view" &&
     (context.granted_via_curriculum_branch ||
      (resource is Exam && resource.owner == principal)))
};
