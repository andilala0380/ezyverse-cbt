// ABAC-02 (PRD 3.5, ADR-0009, Q-065): Guru hanya mengubah paket soal, ujian, dan hasil miliknya
// atau paket yang dibagikan kepadanya. Izin dari cabang kurikulum (Koordinator Kurikulum ke atas,
// termasuk Operator dan Admin Sekolah lewat pewarisan) tidak dibatasi.
@id("ABAC-02")
forbid (principal, action in Action::"owned_content_writes", resource)
when { !context.granted_via_curriculum_branch }
unless {
  (resource is QuestionPackage &&
     (resource.owner == principal || resource.shared_with.contains(principal))) ||
  (resource is Exam && resource.owner == principal)
};
