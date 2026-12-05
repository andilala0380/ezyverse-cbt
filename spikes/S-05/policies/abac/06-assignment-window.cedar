// Draf S-05 untuk ABAC-06 (PRD 3.5), hanya untuk mengukur mode shadow. Jendela 30/60 menit dihitung
// di Rust dan dikirim sebagai `assignment_window_ok` (BE §9.6).
@id("ABAC-06")
forbid (principal, action in Action::"proctoring_actions", resource)
when { !context.granted_via_admin_branch
       && context.grant_scope_kinds.containsAny(["exam", "exam_session", "exam_room"])
       && !context.assignment_window_ok };
