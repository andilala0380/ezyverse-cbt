// BE §9.6, disalin apa adanya.
@id("ABAC-05")
forbid (principal, action in Action::"proctoring_actions", resource)
when { context.proctor_scope == "assigned_only"
       && !context.granted_via_admin_branch
       && !context.grant_scope_kinds.containsAny(["exam", "exam_session", "exam_room"]) };
