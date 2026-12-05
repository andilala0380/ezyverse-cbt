// BE §9.6, disalin apa adanya.
@id("ABAC-04")
forbid (principal, action in [Action::"exports:create", Action::"credentials:decrypt",
                              Action::"access:manage", Action::"data:delete"], resource)
when { principal.impersonating };
