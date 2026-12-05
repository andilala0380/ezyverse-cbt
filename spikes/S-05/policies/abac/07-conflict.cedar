// Draf S-05 untuk ABAC-07 (PRD 3.5), hanya untuk mengukur mode shadow.
@id("ABAC-07")
forbid (principal, action in Action::"proctoring_actions", resource)
when { context.conflict_of_interest };
