// Kebijakan dasar (BE §9.6): izin hanya dari RBAC. ABAC hanya mempersempit (PRD 3.5).
@id("BASE")
permit (principal, action, resource) when { context.rbac_granted };
