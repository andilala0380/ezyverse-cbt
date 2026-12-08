//! Cache izin efektif per sesi `t:{tid}:authz:{sid}` (BE §9.8): daftar grant + `authz_epoch`
//! tenant dan sesi saat dihitung (Q-073). TTL 15 menit, dipendekkan sampai batas masa berlaku
//! penugasan berikutnya. Entri dengan epoch lama diabaikan pemanggil.

use application::ports::authz::{EffectivePermissions, Grant};
use domain::authz::constraints::{AssignmentScope, ScopeRefs};
use domain::authz::{RoleId, ScopeType};
use domain::identity::SessionId;
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::{ClientLike, KeysInterface};
use fred::types::Expiration;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{DragonflyError, fail_fast};
use crate::cedar::GrantCache;

/// TTL cache izin (BE §9.8).
pub const AUTHZ_CACHE_TTL_SECS: i64 = 15 * 60;

#[derive(Clone)]
pub struct DragonflyGrantCache {
    client: Client,
}

impl DragonflyGrantCache {
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

fn key(tenant: TenantId, session: SessionId) -> String {
    format!("t:{tenant}:authz:{session}")
}

#[derive(Serialize, Deserialize)]
struct Entry {
    epoch: i64,
    /// `sessions.authz_epoch` (Q-073).
    session_epoch: i64,
    roles: Vec<String>,
    grants: Vec<CachedGrant>,
    /// Detik Unix.
    valid_until: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct CachedGrant {
    permission: String,
    role: String,
    scope_type: String,
    exam_id: Option<String>,
    session_slot_id: Option<String>,
    room_id: Option<String>,
    class_id: Option<String>,
    subject_id: Option<String>,
    via_admin: bool,
    via_curriculum: bool,
}

fn text(id: Option<Uuid>) -> Option<String> {
    id.map(|id| id.to_string())
}

fn encode(permissions: &EffectivePermissions) -> Entry {
    Entry {
        epoch: permissions.epoch,
        session_epoch: permissions.session_epoch,
        roles: permissions.roles.iter().map(ToString::to_string).collect(),
        grants: permissions
            .grants
            .iter()
            .map(|grant| CachedGrant {
                permission: grant.permission.clone(),
                role: grant.role.to_string(),
                scope_type: grant.scope.scope_type().as_str().to_owned(),
                exam_id: text(grant.scope.exam_id()),
                session_slot_id: text(grant.scope.session_slot_id()),
                room_id: text(grant.scope.room_id()),
                class_id: text(grant.scope.class_id()),
                subject_id: text(grant.scope.subject_id()),
                via_admin: grant.via_admin_branch,
                via_curriculum: grant.via_curriculum_branch,
            })
            .collect(),
        valid_until: permissions.valid_until.map(OffsetDateTime::unix_timestamp),
    }
}

/// `None` bila nilai tidak terbaca; pemanggil lalu menghitung dari PostgreSQL.
fn decode(raw: &str) -> Option<EffectivePermissions> {
    let entry: Entry = serde_json::from_str(raw).ok()?;
    let id = |text: &Option<String>| -> Option<Option<Uuid>> {
        match text {
            None => Some(None),
            Some(text) => Uuid::parse_str(text).ok().map(Some),
        }
    };
    let roles = entry
        .roles
        .iter()
        .map(|role| Uuid::parse_str(role).ok().map(RoleId::from_uuid))
        .collect::<Option<Vec<_>>>()?;
    let grants = entry
        .grants
        .iter()
        .map(|grant| {
            let refs = ScopeRefs {
                exam_id: id(&grant.exam_id)?,
                session_slot_id: id(&grant.session_slot_id)?,
                room_id: id(&grant.room_id)?,
                class_id: id(&grant.class_id)?,
                subject_id: id(&grant.subject_id)?,
            };
            Some(Grant {
                permission: grant.permission.clone(),
                role: RoleId::from_uuid(Uuid::parse_str(&grant.role).ok()?),
                scope: AssignmentScope::from_parts(
                    ScopeType::parse(&grant.scope_type).ok()?,
                    refs,
                )?,
                via_admin_branch: grant.via_admin,
                via_curriculum_branch: grant.via_curriculum,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let valid_until = match entry.valid_until {
        None => None,
        Some(secs) => Some(OffsetDateTime::from_unix_timestamp(secs).ok()?),
    };
    Some(EffectivePermissions {
        epoch: entry.epoch,
        session_epoch: entry.session_epoch,
        roles,
        grants,
        valid_until,
    })
}

/// TTL entri: 15 menit, atau sampai batas masa berlaku berikutnya bila lebih dekat. `None` bila
/// batasnya sudah lewat (tidak perlu disimpan).
fn ttl_secs(permissions: &EffectivePermissions, now: OffsetDateTime) -> Option<i64> {
    let ttl = match permissions.valid_until {
        None => AUTHZ_CACHE_TTL_SECS,
        Some(until) => (until - now).whole_seconds().min(AUTHZ_CACHE_TTL_SECS),
    };
    (ttl > 0).then_some(ttl)
}

impl GrantCache for DragonflyGrantCache {
    async fn get(&self, tenant: TenantId, session: SessionId) -> Option<EffectivePermissions> {
        let raw: Option<String> = match self
            .client
            .with_options(&fail_fast())
            .get(key(tenant, session))
            .await
        {
            Ok(raw) => raw,
            Err(error) => {
                tracing::warn!(%error, "cache izin Dragonfly gagal dibaca; dihitung dari database");
                return None;
            }
        };
        let permissions = decode(&raw?);
        if permissions.is_none() {
            tracing::warn!("nilai cache izin Dragonfly tidak terbaca; dihitung dari database");
        }
        permissions
    }

    async fn put(&self, tenant: TenantId, session: SessionId, permissions: &EffectivePermissions) {
        let Some(ttl) = ttl_secs(permissions, OffsetDateTime::now_utc()) else {
            return;
        };
        let value = match serde_json::to_string(&encode(permissions)) {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!(%error, "nilai cache izin gagal disusun");
                return;
            }
        };
        let result: Result<(), DragonflyError> = self
            .client
            .with_options(&fail_fast())
            .set(
                key(tenant, session),
                value,
                Some(Expiration::EX(ttl)),
                None,
                false,
            )
            .await;
        if let Err(error) = result {
            tracing::warn!(%error, "cache izin Dragonfly gagal ditulis");
        }
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::*;

    fn sample(valid_until: Option<OffsetDateTime>) -> EffectivePermissions {
        let id = Uuid::from_u128;
        EffectivePermissions {
            epoch: 7,
            session_epoch: 2,
            roles: vec![RoleId::from_uuid(id(1))],
            grants: vec![
                Grant {
                    permission: "participants:warn".to_owned(),
                    role: RoleId::from_uuid(id(1)),
                    scope: AssignmentScope::ExamRoom {
                        exam_id: id(2),
                        room_id: id(3),
                    },
                    via_admin_branch: false,
                    via_curriculum_branch: true,
                },
                Grant {
                    permission: "exams:view".to_owned(),
                    role: RoleId::from_uuid(id(1)),
                    scope: AssignmentScope::Tenant,
                    via_admin_branch: true,
                    via_curriculum_branch: false,
                },
            ],
            valid_until,
        }
    }

    #[test]
    fn entri_bolak_balik() {
        let until = OffsetDateTime::from_unix_timestamp(1_800_000_000).ok();
        let permissions = sample(until);
        let raw = serde_json::to_string(&encode(&permissions)).unwrap();
        assert_eq!(decode(&raw), Some(permissions));
        assert_eq!(decode("{\"epoch\":1}"), None);
        assert_eq!(decode("bukan json"), None);
    }

    #[test]
    fn ttl_dipendekkan_sampai_batas_masa_berlaku() {
        let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
        assert_eq!(ttl_secs(&sample(None), now), Some(900));
        assert_eq!(
            ttl_secs(&sample(Some(now + Duration::minutes(2))), now),
            Some(120)
        );
        assert_eq!(
            ttl_secs(&sample(Some(now + Duration::hours(2))), now),
            Some(900)
        );
        assert_eq!(ttl_secs(&sample(Some(now)), now), None);
    }
}
