//! Sesi ujian dan ruang ujian (PRD MST-06, 9; Q-113): nama unik per tenant tanpa membedakan huruf
//! besar/kecil dan kapasitas opsional yang di F1-01.4 hanya disimpan. Satu use case untuk kedua
//! entitas ([`MasterEntity`]). Lihat dengan `master:view`, ubah dengan `master:manage`.

use std::marker::PhantomData;

use domain::authz::catalog::perm;
use domain::master::{MasterEntity, SlotCapacity, SlotName};
use shared::error::AppError;
use uuid::Uuid;

use super::{Fields, field};
use crate::ports::authz::{Action, Authorizer, Principal, Resource};
use crate::ports::master::{
    CreateSlotOutcome, DeleteSlotOutcome, NewSlotRecord, SlotPatch, SlotRecord, SlotStore,
    UpdateSlotOutcome,
};

/// Body `POST`; nama yang tidak dikirim berupa string kosong, kapasitas `None` = tidak ditentukan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateSlotInput {
    pub name: String,
    pub capacity: Option<i64>,
}

/// Body `PATCH`; `None` = tidak diubah, `capacity: Some(None)` mengosongkan kapasitas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateSlotInput {
    pub name: Option<String>,
    pub capacity: Option<Option<i64>>,
}

impl Fields {
    fn slot_name(&mut self, text: &str) -> Option<SlotName> {
        if text.trim().is_empty() {
            self.push("name", "required");
            return None;
        }
        let name = SlotName::parse(text).ok();
        if name.is_none() {
            self.push("name", "invalid");
        }
        name
    }

    /// `Some(None)` bila kapasitas dikosongkan; `None` bila tidak sah.
    fn slot_capacity(&mut self, value: Option<i64>) -> Option<Option<SlotCapacity>> {
        match value.map(SlotCapacity::new).transpose() {
            Ok(capacity) => Some(capacity),
            Err(_) => {
                self.push("capacity", "invalid");
                None
            }
        }
    }
}

/// Kelola sesi ujian ([`domain::master::SessionSlot`]) atau ruang ujian ([`domain::master::Room`]).
pub struct ManageSlots<E, S, A> {
    store: S,
    authorizer: A,
    entity: PhantomData<fn() -> E>,
}

impl<E, S: Clone, A: Clone> Clone for ManageSlots<E, S, A> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
            authorizer: self.authorizer.clone(),
            entity: PhantomData,
        }
    }
}

impl<E, S, A> ManageSlots<E, S, A>
where
    E: MasterEntity,
    S: SlotStore<E>,
    A: Authorizer,
{
    pub fn new(store: S, authorizer: A) -> Self {
        Self {
            store,
            authorizer,
            entity: PhantomData,
        }
    }

    async fn permit(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    /// Yang belum dihapus, urut alami menurut nama.
    pub async fn list(&self, who: &Principal) -> Result<Vec<SlotRecord<E>>, AppError> {
        self.permit(who, perm::MASTER_VIEW).await?;
        Ok(self.store.list(who.tenant).await?)
    }

    pub async fn create(
        &self,
        who: &Principal,
        input: CreateSlotInput,
    ) -> Result<SlotRecord<E>, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let name = fields.slot_name(&input.name);
        let capacity = fields.slot_capacity(input.capacity);
        fields.finish()?;
        let (Some(name), Some(capacity)) = (name, capacity) else {
            return Err(AppError::internal("masukan data master tidak lengkap"));
        };
        let record = NewSlotRecord {
            id: E::id_from_uuid(Uuid::now_v7()),
            name,
            capacity,
        };
        match self.store.create(who.tenant, &record).await? {
            CreateSlotOutcome::Created(record) => Ok(record),
            CreateSlotOutcome::NameTaken => Err(field("name", "taken")),
        }
    }

    pub async fn update(
        &self,
        who: &Principal,
        id: E::Id,
        input: UpdateSlotInput,
    ) -> Result<SlotRecord<E>, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let name = input.name.as_deref().map(|text| fields.slot_name(text));
        let capacity = input.capacity.map(|value| fields.slot_capacity(value));
        fields.finish()?;
        let patch = SlotPatch {
            name: name.flatten(),
            capacity: capacity.flatten(),
        };
        match self.store.update(who.tenant, id, &patch).await? {
            UpdateSlotOutcome::Updated(record) => Ok(record),
            UpdateSlotOutcome::NotFound => Err(AppError::not_found(E::ENTITY)),
            UpdateSlotOutcome::NameTaken => Err(field("name", "taken")),
        }
    }

    /// Soft delete (BE §10.5); sesi yang masih dijadwalkan di ujian ditolak `in_use` (Q-129).
    pub async fn delete(&self, who: &Principal, id: E::Id) -> Result<(), AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        match self.store.delete(who.tenant, id).await? {
            DeleteSlotOutcome::Deleted => Ok(()),
            DeleteSlotOutcome::NotFound => Err(AppError::not_found(E::ENTITY)),
            DeleteSlotOutcome::InUse => Err(field("id", "in_use")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::identity::{SessionId, UserId};
    use domain::master::{Room, SessionSlot, SessionSlotId};
    use domain::tenant::TenantId;
    use serde_json::json;
    use shared::error::{DenyReason, ErrorCode};
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::EffectivePermissions;
    use crate::ports::master::MasterPortError;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const SLOT: SessionSlotId = SessionSlotId::from_uuid(Uuid::from_u128(11));

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: UserId::from_uuid(Uuid::from_u128(2)),
            session: SessionId::from_uuid(Uuid::from_u128(3)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn capacity(value: i64) -> Option<SlotCapacity> {
        SlotCapacity::new(value).ok()
    }

    fn record<E: MasterEntity>(
        id: E::Id,
        name: &str,
        capacity: Option<SlotCapacity>,
    ) -> SlotRecord<E> {
        SlotRecord {
            id,
            name: name.to_owned(),
            capacity,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[derive(Default)]
    struct Fake {
        allow: Vec<&'static str>,
        authorized: Mutex<Vec<&'static str>>,
        created: Mutex<Vec<(Uuid, String, Option<SlotCapacity>)>>,
        patches: Mutex<Vec<SlotPatch>>,
        name_taken: bool,
        missing: bool,
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            _: &Resource,
        ) -> Result<(), AppError> {
            self.authorized.lock().unwrap().push(action.key);
            if self.allow.contains(&action.key) {
                Ok(())
            } else {
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({ "permission": action.key }),
                })
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            Err(AppError::internal("tidak dipakai"))
        }
    }

    impl<E: MasterEntity> SlotStore<E> for &Fake {
        async fn list(&self, _: TenantId) -> Result<Vec<SlotRecord<E>>, MasterPortError> {
            Ok(vec![record(
                E::id_from_uuid(Uuid::from_u128(11)),
                "Sesi 1",
                None,
            )])
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewSlotRecord<E>,
        ) -> Result<CreateSlotOutcome<E>, MasterPortError> {
            self.created.lock().unwrap().push((
                E::id_as_uuid(new.id),
                new.name.as_str().to_owned(),
                new.capacity,
            ));
            Ok(if self.name_taken {
                CreateSlotOutcome::NameTaken
            } else {
                CreateSlotOutcome::Created(record(new.id, new.name.as_str(), new.capacity))
            })
        }

        async fn update(
            &self,
            _: TenantId,
            id: E::Id,
            patch: &SlotPatch,
        ) -> Result<UpdateSlotOutcome<E>, MasterPortError> {
            self.patches.lock().unwrap().push(patch.clone());
            Ok(if self.missing {
                UpdateSlotOutcome::NotFound
            } else if self.name_taken {
                UpdateSlotOutcome::NameTaken
            } else {
                UpdateSlotOutcome::Updated(record(id, "Sesi 1", None))
            })
        }

        async fn delete(
            &self,
            _: TenantId,
            _: E::Id,
        ) -> Result<DeleteSlotOutcome, MasterPortError> {
            Ok(if self.missing {
                DeleteSlotOutcome::NotFound
            } else {
                DeleteSlotOutcome::Deleted
            })
        }
    }

    fn manager() -> Fake {
        Fake {
            allow: vec!["master:view", "master:manage"],
            ..Fake::default()
        }
    }

    fn slots(fake: &Fake) -> ManageSlots<SessionSlot, &Fake, &Fake> {
        ManageSlots::new(fake, fake)
    }

    fn fields(err: &AppError) -> Vec<(String, String)> {
        assert_eq!(err.code(), ErrorCode::ValidationFailed, "{err:?}");
        match err {
            AppError::Validation { fields, .. } => fields
                .iter()
                .map(|f| (f.field.clone(), f.code.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
            .collect()
    }

    fn input(name: &str, capacity: Option<i64>) -> CreateSlotInput {
        CreateSlotInput {
            name: name.to_owned(),
            capacity,
        }
    }

    #[tokio::test]
    async fn izin_dicek_sebelum_masukan() {
        let fake = Fake {
            allow: vec!["master:view"],
            ..Fake::default()
        };
        let slots = slots(&fake);
        assert_eq!(slots.list(&principal()).await.expect("lihat").len(), 1);
        let err = slots
            .create(&principal(), input("Sesi 1", None))
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = slots
            .update(&principal(), SLOT, UpdateSlotInput::default())
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = slots
            .delete(&principal(), SLOT)
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            [
                "master:view",
                "master:manage",
                "master:manage",
                "master:manage"
            ]
        );
        assert!(fake.created.lock().unwrap().is_empty());
        assert!(fake.patches.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn buat_memangkas_nama_dan_memvalidasi_semua_field() {
        let fake = manager();
        let slots = slots(&fake);
        let long = "n".repeat(65);
        for (body, expected) in [
            (CreateSlotInput::default(), pairs(&[("name", "required")])),
            (
                input(&long, Some(0)),
                pairs(&[("name", "invalid"), ("capacity", "invalid")]),
            ),
            (
                input("  ", Some(10_000)),
                pairs(&[("name", "required"), ("capacity", "invalid")]),
            ),
        ] {
            let err = slots
                .create(&principal(), body)
                .await
                .expect_err("tidak sah");
            assert_eq!(fields(&err), expected);
        }
        assert!(fake.created.lock().unwrap().is_empty());

        let created = slots
            .create(&principal(), input("  Sesi 1 ", Some(36)))
            .await
            .expect("dibuat");
        assert_eq!(
            (created.name.as_str(), created.capacity),
            ("Sesi 1", capacity(36))
        );
        let tanpa_kapasitas = slots
            .create(&principal(), input("Sesi 2", None))
            .await
            .expect("dibuat");
        assert_eq!(tanpa_kapasitas.capacity, None);
        let stored = fake.created.lock().unwrap().clone();
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[0].0, created.id.as_uuid());
        assert_eq!(stored[0].0.get_version_num(), 7, "UUIDv7 (BE §10.2)");
    }

    #[tokio::test]
    async fn nama_dipakai_menjadi_taken() {
        let fake = Fake {
            name_taken: true,
            ..manager()
        };
        let rooms: ManageSlots<Room, _, _> = ManageSlots::new(&fake, &fake);
        let err = rooms
            .create(&principal(), input("Ruang 1", Some(20)))
            .await
            .expect_err("nama dipakai");
        assert_eq!(fields(&err), pairs(&[("name", "taken")]));
        let err = rooms
            .update(
                &principal(),
                Room::id_from_uuid(Uuid::from_u128(12)),
                UpdateSlotInput {
                    name: Some("ruang 1".to_owned()),
                    ..UpdateSlotInput::default()
                },
            )
            .await
            .expect_err("nama dipakai");
        assert_eq!(fields(&err), pairs(&[("name", "taken")]));
    }

    #[tokio::test]
    async fn ubah_hanya_field_yang_dikirim() {
        let fake = manager();
        let slots = slots(&fake);
        let err = slots
            .update(
                &principal(),
                SLOT,
                UpdateSlotInput {
                    name: Some(" ".to_owned()),
                    capacity: Some(Some(-5)),
                },
            )
            .await
            .expect_err("tidak sah");
        assert_eq!(
            fields(&err),
            pairs(&[("name", "required"), ("capacity", "invalid")])
        );
        assert!(fake.patches.lock().unwrap().is_empty());

        for (body, patch) in [
            (UpdateSlotInput::default(), SlotPatch::default()),
            (
                UpdateSlotInput {
                    name: Some(" Sesi 3 ".to_owned()),
                    ..UpdateSlotInput::default()
                },
                SlotPatch {
                    name: SlotName::parse("Sesi 3").ok(),
                    capacity: None,
                },
            ),
            (
                UpdateSlotInput {
                    capacity: Some(Some(40)),
                    ..UpdateSlotInput::default()
                },
                SlotPatch {
                    name: None,
                    capacity: Some(capacity(40)),
                },
            ),
            (
                UpdateSlotInput {
                    capacity: Some(None),
                    ..UpdateSlotInput::default()
                },
                SlotPatch {
                    name: None,
                    capacity: Some(None),
                },
            ),
        ] {
            fake.patches.lock().unwrap().clear();
            slots
                .update(&principal(), SLOT, body)
                .await
                .expect("diubah");
            assert_eq!(*fake.patches.lock().unwrap(), [patch]);
        }
    }

    #[tokio::test]
    async fn tidak_ditemukan_memakai_nama_entitas() {
        let missing = Fake {
            missing: true,
            ..manager()
        };
        let err = slots(&missing)
            .update(&principal(), SLOT, UpdateSlotInput::default())
            .await
            .expect_err("tidak ada");
        assert!(
            matches!(
                err,
                AppError::NotFound {
                    entity: "session_slot"
                }
            ),
            "{err:?}"
        );
        let rooms: ManageSlots<Room, _, _> = ManageSlots::new(&missing, &missing);
        let err = rooms
            .delete(&principal(), Room::id_from_uuid(Uuid::from_u128(12)))
            .await
            .expect_err("tidak ada");
        assert!(
            matches!(err, AppError::NotFound { entity: "room" }),
            "{err:?}"
        );

        let fake = manager();
        slots(&fake)
            .delete(&principal(), SLOT)
            .await
            .expect("dihapus");
    }
}
