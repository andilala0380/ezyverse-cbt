//! Wacana multimedia milik satu paket soal (PRD QB-05; Q-127 opsi a).
//!
//! - **Lihat:** mengikuti aturan lihat paket (Q-125); wacana yang tidak ada atau paketnya tidak
//!   terlihat dijawab `not_found` (`passage`).
//! - **Buat:** `questions:create` pada tenant, lalu `questions:update` pada paket induk (ABAC-02),
//!   seperti soal.
//! - **Ubah, hapus:** `questions:update` / `questions:delete` pada paket induk; penerima berbagi
//!   hanya melihat. Wacana yang masih dipakai soal ditolak `in_use`.
//! - **Kunci paket (QB-12, Q-135):** buat, ubah, dan hapus wacana pada paket yang sudah dikerjakan
//!   peserta ditolak `package_locked`, setelah izin, `not_found`, dan validasi body.
//! - **Media:** gambar, audio, dan video dirujuk `media:{media_id}` (BE §14); rujukan ke media yang
//!   tidak ada, sudah dihapus, atau bukan media soal membuat `content` tidak sah. Statistik media
//!   dihitung dari rujukan yang ada saat dibaca.

use std::collections::BTreeSet;

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::media::{MediaAssetId, MediaKind};
use domain::question_bank::{
    PassageDraft, PassageId, QuestionPackageId, media_refs, validate_passage,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared::error::{AppError, ErrorCode};
use shared::pagination::{Page, decode_cursor, page_limit};
use time::OffsetDateTime;
use uuid::Uuid;

use super::package_locked;
use super::packages::ManagePackages;
use crate::master::{Fields, field};
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::passages::{
    NewPassage, Passage, PassageDeleted, PassagePortError, PassageQuery, PassageSaved,
    PassageStore,
};
use crate::ports::question_packages::QuestionPackageStore;

impl From<PassagePortError> for AppError {
    fn from(err: PassagePortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama entitas di galat `not_found`.
const ENTITY: &str = "passage";

/// `resource_type` entri audit.
const RESOURCE_TYPE: &str = "passage";

/// Saringan `GET /admin/passages`, belum divalidasi; `package_id` wajib.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListPassagesInput {
    pub package_id: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Body `POST /admin/passages`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreatePassageInput {
    pub package_id: Option<String>,
    pub title: String,
    pub content: String,
}

/// Body `PUT /admin/passages/{id}`; paket tidak dapat dipindah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdatePassageInput {
    pub title: String,
    pub content: String,
}

/// Jumlah media unik yang dirujuk wacana per jenis (QB-05).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MediaStats {
    pub image: u32,
    pub audio: u32,
    pub video: u32,
}

/// Wacana beserta media yang dirujuknya dan masih ada, urut ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassageView {
    pub passage: Passage,
    pub media: Vec<(MediaAssetId, MediaKind)>,
}

impl PassageView {
    pub fn media_stats(&self) -> MediaStats {
        let mut stats = MediaStats::default();
        for (_, kind) in &self.media {
            let count = match kind {
                MediaKind::Image => &mut stats.image,
                MediaKind::Audio => &mut stats.audio,
                MediaKind::Video => &mut stats.video,
            };
            *count = count.saturating_add(1);
        }
        stats
    }
}

/// Kunci cursor daftar wacana: waktu dibuat (nanodetik Unix) dan ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct PassageCursor {
    created_at: i128,
    id: u128,
}

impl PassageCursor {
    fn of(view: &PassageView) -> Self {
        Self {
            created_at: view.passage.created_at.unix_timestamp_nanos(),
            id: view.passage.id.as_uuid().as_u128(),
        }
    }

    fn key(self) -> Option<(OffsetDateTime, PassageId)> {
        Some((
            OffsetDateTime::from_unix_timestamp_nanos(self.created_at).ok()?,
            PassageId::from_uuid(Uuid::from_u128(self.id)),
        ))
    }
}

fn audit(
    who: &Principal,
    action: AuditAction,
    package: QuestionPackageId,
    id: PassageId,
) -> AuditEntry {
    let mut entry = AuditEntry::new(Actor::User(who.user), action, Some(who.client_ip));
    entry.resource_type = Some(RESOURCE_TYPE.to_owned());
    entry.resource_id = Some(id.to_string());
    entry
        .details
        .insert("package_id".to_owned(), json!(package.to_string()));
    entry
}

/// ID paket dari teks; yang kosong atau tidak sah dicatat pada `package_id`.
fn package_id(fields: &mut Fields, text: Option<&str>) -> Option<QuestionPackageId> {
    match text.map(str::trim) {
        None | Some("") => {
            fields.push("package_id", "required");
            None
        }
        Some(text) => {
            let id = Uuid::parse_str(text).ok().map(QuestionPackageId::from_uuid);
            if id.is_none() {
                fields.push("package_id", "invalid");
            }
            id
        }
    }
}

/// Wacana tersimpan, atau galatnya: `not_found` (`missing`) atau `package_locked`.
fn saved(outcome: PassageSaved, missing: &'static str) -> Result<Passage, AppError> {
    match outcome {
        PassageSaved::Saved(passage) => Ok(passage),
        PassageSaved::NotFound => Err(AppError::not_found(missing)),
        PassageSaved::Locked => Err(package_locked()),
    }
}

/// Kelola wacana dalam paket.
#[derive(Clone)]
pub struct ManagePassages<P, S, A> {
    packages: ManagePackages<P, A>,
    store: S,
}

impl<P, S, A> ManagePassages<P, S, A>
where
    P: QuestionPackageStore,
    S: PassageStore,
    A: Authorizer,
{
    pub fn new(packages: ManagePackages<P, A>, store: S) -> Self {
        Self { packages, store }
    }

    /// Media yang dirujuk `contents` dan masih ada, urut ID.
    async fn media(
        &self,
        who: &Principal,
        contents: impl Iterator<Item = &str>,
    ) -> Result<Vec<(MediaAssetId, MediaKind)>, AppError> {
        let refs: Vec<MediaAssetId> = contents
            .flat_map(media_refs)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if refs.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = self.store.media_kinds(who.tenant, &refs).await?;
        found.sort_by_key(|(id, _)| *id);
        found.dedup_by_key(|(id, _)| *id);
        Ok(found)
    }

    async fn view(&self, who: &Principal, passage: Passage) -> Result<PassageView, AppError> {
        let media = self
            .media(who, std::iter::once(passage.content.as_str()))
            .await?;
        Ok(PassageView { passage, media })
    }

    /// Judul dan konten tervalidasi; rujukan media yang tidak ada membuat `content` tidak sah.
    async fn validate(
        &self,
        who: &Principal,
        fields: &mut Fields,
        title: String,
        content: String,
    ) -> Result<Option<(String, String)>, AppError> {
        let media_ok = {
            let refs = media_refs(&content);
            refs.is_empty()
                || self
                    .media(who, std::iter::once(content.as_str()))
                    .await?
                    .len()
                    == refs.len()
        };
        let (valid, mut issues) = match validate_passage(PassageDraft { title, content }) {
            Ok(valid) => (Some((valid.title, valid.content)), Vec::new()),
            Err(issues) => (None, issues),
        };
        if !media_ok && !issues.iter().any(|(name, _)| name == "content") {
            issues.push(("content".to_owned(), "invalid"));
        }
        for (name, code) in &issues {
            fields.push(name, code);
        }
        Ok(valid.filter(|_| issues.is_empty()))
    }

    /// Wacana yang ada dan paketnya terlihat oleh pelaku; selain itu `not_found` (`passage`).
    async fn visible(&self, who: &Principal, id: PassageId) -> Result<Passage, AppError> {
        let passage = self
            .store
            .find(who.tenant, id)
            .await?
            .ok_or(AppError::not_found(ENTITY))?;
        match self.packages.visible(who, passage.package_id).await {
            Ok(_) => Ok(passage),
            Err(err) if err.code() == ErrorCode::NotFound => Err(AppError::not_found(ENTITY)),
            Err(err) => Err(err),
        }
    }

    /// Satu halaman wacana paket yang terlihat oleh pelaku, urut `created_at, id`.
    pub async fn list(
        &self,
        who: &Principal,
        input: ListPassagesInput,
    ) -> Result<Page<PassageView>, AppError> {
        let mut fields = Fields::default();
        let package = package_id(&mut fields, input.package_id.as_deref());
        let after = match input.cursor.as_deref() {
            None => Some(None),
            Some(cursor) => {
                match decode_cursor::<PassageCursor>(cursor).and_then(PassageCursor::key) {
                    Some(key) => Some(Some(key)),
                    None => {
                        fields.push("cursor", "invalid");
                        None
                    }
                }
            }
        };
        let limit = page_limit(input.limit);
        if limit.is_none() {
            fields.push("limit", "invalid");
        }
        fields.finish()?;
        let (Some(package), Some(after), Some(limit)) = (package, after, limit) else {
            return Err(AppError::internal("saringan wacana tidak lengkap"));
        };
        self.packages.visible(who, package).await?;
        let query = PassageQuery {
            after,
            fetch: limit.saturating_add(1),
        };
        let rows = self.store.list(who.tenant, package, &query).await?;
        let media = self
            .media(who, rows.iter().map(|p| p.content.as_str()))
            .await?;
        let views = rows
            .into_iter()
            .map(|passage| {
                let refs = media_refs(&passage.content);
                let media = media
                    .iter()
                    .filter(|(id, _)| refs.contains(id))
                    .copied()
                    .collect();
                PassageView { passage, media }
            })
            .collect();
        Ok(Page::from_rows(views, limit, PassageCursor::of))
    }

    /// Satu wacana yang terlihat oleh pelaku.
    pub async fn get(&self, who: &Principal, id: PassageId) -> Result<PassageView, AppError> {
        let passage = self.visible(who, id).await?;
        self.view(who, passage).await
    }

    /// Wacana baru di paket `input.package_id`.
    pub async fn create(
        &self,
        who: &Principal,
        input: CreatePassageInput,
    ) -> Result<PassageView, AppError> {
        self.packages
            .authorizer
            .authorize(who, perm::QUESTIONS_CREATE, &Resource::tenant(who.tenant))
            .await?;
        let mut fields = Fields::default();
        let package = package_id(&mut fields, input.package_id.as_deref());
        let valid = self
            .validate(who, &mut fields, input.title, input.content)
            .await?;
        fields.finish()?;
        let (Some(package), Some((title, content))) = (package, valid) else {
            return Err(AppError::internal("wacana tidak lengkap setelah validasi"));
        };
        self.packages
            .permitted(who, package, perm::QUESTIONS_UPDATE)
            .await?;
        let id = PassageId::from_uuid(Uuid::now_v7());
        let passage = NewPassage {
            id,
            package_id: package,
            title,
            content,
            created_by: who.user,
        };
        let entry = audit(who, AuditAction::PassageCreate, package, id);
        let created = saved(
            self.store.create(who.tenant, &passage, &entry).await?,
            "question_package",
        )?;
        self.view(who, created).await
    }

    /// Mengganti judul dan konten wacana.
    pub async fn update(
        &self,
        who: &Principal,
        id: PassageId,
        input: UpdatePassageInput,
    ) -> Result<PassageView, AppError> {
        let existing = self.visible(who, id).await?;
        self.packages
            .permitted(who, existing.package_id, perm::QUESTIONS_UPDATE)
            .await?;
        let mut fields = Fields::default();
        let valid = self
            .validate(who, &mut fields, input.title, input.content)
            .await?;
        fields.finish()?;
        let Some((title, content)) = valid else {
            return Err(AppError::internal("wacana tidak lengkap setelah validasi"));
        };
        let entry = audit(who, AuditAction::PassageUpdate, existing.package_id, id);
        let updated = saved(
            self.store
                .update(who.tenant, id, &title, &content, &entry)
                .await?,
            ENTITY,
        )?;
        self.view(who, updated).await
    }

    /// Soft delete; wacana yang masih dipakai soal ditolak `in_use` (Q-127).
    pub async fn delete(&self, who: &Principal, id: PassageId) -> Result<(), AppError> {
        let existing = self.visible(who, id).await?;
        self.packages
            .permitted(who, existing.package_id, perm::QUESTIONS_DELETE)
            .await?;
        let entry = audit(who, AuditAction::PassageDelete, existing.package_id, id);
        match self.store.delete(who.tenant, id, &entry).await? {
            PassageDeleted::Deleted => Ok(()),
            PassageDeleted::NotFound => Err(AppError::not_found(ENTITY)),
            PassageDeleted::InUse => Err(field("id", "in_use")),
            PassageDeleted::Locked => Err(package_locked()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::question_bank::ShareMode;
    use domain::tenant::TenantId;

    use super::*;
    use crate::ports::question_packages::PackageShare;
    use crate::question_bank::packages::tests::{
        FRIEND, GURU, OTHER, PACKAGE, fields, guru, package, pairs, principal,
    };

    const PASSAGE: PassageId = PassageId::from_uuid(Uuid::from_u128(40));
    const IMAGE: &str = "0193a000-0000-7000-8000-0000000000a1";
    const AUDIO: &str = "0193a000-0000-7000-8000-0000000000a2";
    const PHOTO: &str = "0193a000-0000-7000-8000-0000000000a3";

    fn media(text: &str) -> MediaAssetId {
        MediaAssetId::from_uuid(Uuid::parse_str(text).unwrap())
    }

    /// Media yang ada: satu gambar dan satu audio (foto siswa tidak termasuk).
    #[derive(Default)]
    struct Store {
        existing: Option<Passage>,
        deleted: Option<PassageDeleted>,
        /// Paket sudah dikerjakan peserta: buat dan ubah dijawab `Locked`.
        locked: bool,
        created: Mutex<Vec<(NewPassage, AuditEntry)>>,
        updated: Mutex<Vec<(String, String)>>,
    }

    fn stored(content: &str) -> Passage {
        Passage {
            id: PASSAGE,
            package_id: PACKAGE,
            title: "Teks bacaan".to_owned(),
            content: content.to_owned(),
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    impl PassageStore for &Store {
        async fn list(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            _: &PassageQuery,
        ) -> Result<Vec<Passage>, PassagePortError> {
            Ok(self.existing.clone().into_iter().collect())
        }

        async fn find(
            &self,
            _: TenantId,
            _: PassageId,
        ) -> Result<Option<Passage>, PassagePortError> {
            Ok(self.existing.clone())
        }

        async fn media_kinds(
            &self,
            _: TenantId,
            ids: &[MediaAssetId],
        ) -> Result<Vec<(MediaAssetId, MediaKind)>, PassagePortError> {
            let known = [
                (media(IMAGE), MediaKind::Image),
                (media(AUDIO), MediaKind::Audio),
            ];
            Ok(known
                .into_iter()
                .filter(|(id, _)| ids.contains(id))
                .collect())
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewPassage,
            audit: &AuditEntry,
        ) -> Result<PassageSaved, PassagePortError> {
            if self.locked {
                return Ok(PassageSaved::Locked);
            }
            self.created
                .lock()
                .unwrap()
                .push((new.clone(), audit.clone()));
            Ok(PassageSaved::Saved(Passage {
                id: new.id,
                title: new.title.clone(),
                ..stored(&new.content)
            }))
        }

        async fn update(
            &self,
            _: TenantId,
            _: PassageId,
            title: &str,
            content: &str,
            _: &AuditEntry,
        ) -> Result<PassageSaved, PassagePortError> {
            if self.locked {
                return Ok(PassageSaved::Locked);
            }
            self.updated
                .lock()
                .unwrap()
                .push((title.to_owned(), content.to_owned()));
            Ok(self
                .existing
                .clone()
                .map_or(PassageSaved::NotFound, |p| {
                    PassageSaved::Saved(Passage {
                        title: title.to_owned(),
                        content: content.to_owned(),
                        ..p
                    })
                }))
        }

        async fn delete(
            &self,
            _: TenantId,
            _: PassageId,
            _: &AuditEntry,
        ) -> Result<PassageDeleted, PassagePortError> {
            Ok(self.deleted.unwrap_or(PassageDeleted::NotFound))
        }
    }

    fn input(content: &str) -> CreatePassageInput {
        CreatePassageInput {
            package_id: Some(PACKAGE.to_string()),
            title: " Teks bacaan ".to_owned(),
            content: content.to_owned(),
        }
    }

    #[tokio::test]
    async fn buat_memeriksa_paket_media_dan_mencatat_audit() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let store = Store::default();
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &store);
        let content = format!(
            "![peta|300](media:{IMAGE}) dan [audio](media:{AUDIO}) serta media:{IMAGE} lagi."
        );
        let view = uc.create(&principal(GURU), input(&content)).await.unwrap();
        assert_eq!(view.passage.title, "Teks bacaan");
        assert_eq!(
            view.media_stats(),
            MediaStats {
                image: 1,
                audio: 1,
                video: 0
            }
        );
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            [("questions:create", None), ("questions:update", Some(GURU))]
        );
        let created = store.created.lock().unwrap();
        let (new, entry) = &created[0];
        assert_eq!(new.package_id, PACKAGE);
        assert_eq!(new.created_by, GURU);
        assert_eq!(entry.action, AuditAction::PassageCreate);
        assert_eq!(entry.resource_id, Some(new.id.to_string()));
        assert_eq!(entry.details["package_id"], json!(PACKAGE.to_string()));
    }

    #[tokio::test]
    async fn galat_field_paket_judul_dan_media() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let store = Store::default();
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &store);
        let err = uc
            .create(
                &principal(GURU),
                CreatePassageInput {
                    package_id: None,
                    title: String::new(),
                    content: format!("Foto siswa media:{PHOTO}"),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("package_id", "required"),
                ("title", "required"),
                ("content", "invalid"),
            ])
        );
        let mut bad = input("Teks");
        bad.package_id = Some("bukan-uuid".to_owned());
        let err = uc.create(&principal(GURU), bad).await.unwrap_err();
        assert_eq!(fields(&err), pairs(&[("package_id", "invalid")]));
        assert!(store.created.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn penerima_berbagi_hanya_melihat_dan_paket_tak_terlihat_404() {
        let shared = package(
            OTHER,
            vec![PackageShare {
                user_id: GURU,
                mode: ShareMode::View,
            }],
        );
        let mut fake = guru(Some(shared));
        fake.allow = vec!["questions:view", "questions:create"];
        let store = Store {
            existing: Some(stored("Teks")),
            ..Store::default()
        };
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &store);
        assert!(uc.get(&principal(GURU), PASSAGE).await.is_ok());
        let update = UpdatePassageInput {
            title: "Baru".to_owned(),
            content: "Isi".to_owned(),
        };
        let err = uc
            .update(&principal(GURU), PASSAGE, update.clone())
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = uc.delete(&principal(GURU), PASSAGE).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert!(store.updated.lock().unwrap().is_empty());

        // Paket orang lain yang tidak dibagikan: wacananya tidak ada bagi pelaku.
        let hidden = guru(Some(package(FRIEND, Vec::new())));
        let uc = ManagePassages::new(ManagePackages::new(&hidden, &hidden), &store);
        for err in [
            uc.get(&principal(GURU), PASSAGE).await.unwrap_err(),
            uc.update(&principal(GURU), PASSAGE, update)
                .await
                .unwrap_err(),
            uc.delete(&principal(GURU), PASSAGE).await.unwrap_err(),
        ] {
            assert_eq!(err.code(), ErrorCode::NotFound);
            assert!(
                matches!(err, AppError::NotFound { entity: ENTITY }),
                "{err:?}"
            );
        }
    }

    #[tokio::test]
    async fn hapus_wacana_terpakai_ditolak_in_use() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let store = Store {
            existing: Some(stored("Teks")),
            deleted: Some(PassageDeleted::InUse),
            ..Store::default()
        };
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &store);
        let err = uc.delete(&principal(GURU), PASSAGE).await.unwrap_err();
        assert_eq!(fields(&err), pairs(&[("id", "in_use")]));
        let store = Store {
            existing: Some(stored("Teks")),
            deleted: Some(PassageDeleted::Deleted),
            ..Store::default()
        };
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &store);
        uc.delete(&principal(GURU), PASSAGE).await.unwrap();
        let missing = Store::default();
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &missing);
        let err = uc.delete(&principal(GURU), PASSAGE).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn paket_terkunci_menolak_buat_ubah_hapus_setelah_validasi() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let store = Store {
            existing: Some(stored("Teks")),
            deleted: Some(PassageDeleted::Locked),
            locked: true,
            ..Store::default()
        };
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &store);
        let who = principal(GURU);
        let err = uc.create(&who, input("Teks baru")).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::PackageLocked);
        let edit = UpdatePassageInput {
            title: "Judul".to_owned(),
            content: "Isi".to_owned(),
        };
        let err = uc.update(&who, PASSAGE, edit).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::PackageLocked);
        let err = uc.delete(&who, PASSAGE).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::PackageLocked);
        // Body tidak sah tetap dijawab `validation_failed` lebih dulu.
        let err = uc.create(&who, input("")).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
    }

    #[tokio::test]
    async fn daftar_wajib_paket_dan_statistik_per_wacana() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let store = Store {
            existing: Some(stored(&format!("media:{AUDIO} media:{PHOTO}"))),
            ..Store::default()
        };
        let uc = ManagePassages::new(ManagePackages::new(&fake, &fake), &store);
        let err = uc
            .list(
                &principal(GURU),
                ListPassagesInput {
                    package_id: None,
                    cursor: Some("zz".to_owned()),
                    limit: Some(500),
                },
            )
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("package_id", "required"),
                ("cursor", "invalid"),
                ("limit", "invalid"),
            ])
        );
        let page = uc
            .list(
                &principal(GURU),
                ListPassagesInput {
                    package_id: Some(PACKAGE.to_string()),
                    ..ListPassagesInput::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].media, vec![(media(AUDIO), MediaKind::Audio)]);
        assert_eq!(page.next_cursor, None);
    }
}
