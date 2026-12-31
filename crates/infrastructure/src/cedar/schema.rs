//! Teks skema Cedar dihasilkan dari katalog izin (BE §9.6, Q-065). `cargo xtask gen-cedar-schema`
//! menulisnya ke `policies/schema.cedarschema`; `cargo xtask check-cedar` memastikan berkas itu sama
//! dengan [`schema_text`].

use domain::authz::catalog::PERMISSIONS;
use domain::authz::policy::ActionGroup;

const HEADER: &str = "\
// Dihasilkan `cargo xtask gen-cedar-schema` dari crates/domain/src/authz (katalog izin dan grup
// action, BE §9.6, Q-065). Jangan diubah manual; `cargo xtask check-cedar` memeriksanya.

entity Role;
entity Tenant;
entity User in [Role] { impersonating: Bool };
entity Exam { owner: User, status: String };
entity Participant { exam: Exam };
entity QuestionPackage { owner: User, shared_with: Set<User> };

// Context per request (BE §9.6). Atribut ABAC-08 ditambahkan bersama kebijakannya.
type Ctx = {
  rbac_granted: Bool,
  grant_scope_kinds: Set<String>,
  granted_via_admin_branch: Bool,
  granted_via_curriculum_branch: Bool,
  tenant_status: String,
  proctor_scope: String,
  assignment_window_ok: Bool,
  conflict_of_interest: Bool,
  client_ip: ipaddr
};

// Grup action (bukan izin).
";

/// Skema Cedar lengkap untuk katalog izin saat ini.
pub fn schema_text() -> String {
    let mut out = String::from(HEADER);
    for group in ActionGroup::ALL {
        out.push_str(&format!("action \"{}\";\n", group.name()));
    }
    out.push_str("\n// Satu action per kunci izin di catalog.rs.\n");
    for def in PERMISSIONS {
        let groups: Vec<String> = ActionGroup::of(def)
            .map(|group| format!("Action::\"{}\"", group.name()))
            .collect();
        let member_of = if groups.is_empty() {
            String::new()
        } else {
            format!(" in [{}]", groups.join(", "))
        };
        let resources: Vec<&str> = def
            .resources
            .iter()
            .map(|kind| kind.entity_type())
            .collect();
        out.push_str(&format!(
            "action \"{}\"{member_of}\n  appliesTo {{ principal: [User], resource: [{}], context: Ctx }};\n",
            def.key,
            resources.join(", ")
        ));
    }
    out
}
