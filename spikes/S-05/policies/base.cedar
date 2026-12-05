// BE §9.6, disalin apa adanya.
@id("BASE")
permit (principal, action, resource) when { context.rbac_granted };
