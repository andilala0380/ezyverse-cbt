// BE §9.6, disalin apa adanya.
@id("ABAC-03")
forbid (principal, action, resource)
when { context.tenant_status == "suspended" }
unless { action in Action::"exam_runtime_writes" };
