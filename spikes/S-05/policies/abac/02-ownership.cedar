// Draf S-05 untuk ABAC-02 (PRD 3.5); teks final dibuat di F0-14. Guru hanya mengubah paket soal
// dan ujian miliknya, atau paket yang dibagikan kepadanya. Izin dari cabang kurikulum
// (Koordinator Kurikulum ke atas) tidak dibatasi.
@id("ABAC-02")
forbid (principal, action in Action::"owned_content_writes", resource)
when { !context.granted_via_curriculum_branch }
unless {
  (resource is QuestionPackage &&
     (resource.owner == principal || resource.shared_with.contains(principal))) ||
  (resource is Exam && resource.owner == principal)
};
