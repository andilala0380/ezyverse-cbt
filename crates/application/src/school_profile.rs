//! Profil sekolah dan kepala sekolah (PRD SET-01, AUD-02; BE §14; Q-184 opsi a): isian teks, logo,
//! dan tanda tangan atau stempel.

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::media::MediaFormat;
use domain::school_profile::{MAX_PROFILE_IMAGE_BYTES, ProfileImage, ProfileText};
use shared::error::{AppError, FieldError};

use crate::media::{Accepted, MediaUpload, put_upload};
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Action, Authorizer, Principal, Resource};
use crate::ports::school_profile::{SchoolProfile, SchoolProfileStore};
use crate::ports::storage::{ByteSource, ObjectStorage};
use crate::upload_job::remove_object;

pub struct ManageSchoolProfile<P, S, A> {
    profiles: P,
    storage: S,
    authorizer: A,
}

impl<P: SchoolProfileStore, S: ObjectStorage, A: Authorizer> ManageSchoolProfile<P, S, A> {
    pub fn new(profiles: P, storage: S, authorizer: A) -> Self {
        Self {
            profiles,
            storage,
            authorizer,
        }
    }

    async fn allow(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    pub async fn get(&self, who: &Principal) -> Result<SchoolProfile, AppError> {
        self.allow(who, perm::SETTINGS_VIEW).await?;
        Ok(self.profiles.get(who.tenant).await?)
    }

    pub async fn save_text(
        &self,
        who: &Principal,
        text: ProfileText,
    ) -> Result<SchoolProfile, AppError> {
        self.allow(who, perm::SETTINGS_UPDATE).await?;
        let text = text.validated().map_err(|errors| {
            AppError::validation(
                errors
                    .into_iter()
                    .map(|(field, code)| FieldError {
                        field: field.to_owned(),
                        code: code.to_owned(),
                    })
                    .collect(),
            )
        })?;
        Ok(self
            .profiles
            .save_text(who.tenant, &text, audit(who))
            .await?)
    }

    /// Langkah pertama memasang gambar: otorisasi, sebelum body request dibaca.
    pub async fn permit_image<'a>(
        &'a self,
        who: &'a Principal,
        image: ProfileImage,
    ) -> Result<ImagePermit<'a, P, S, A>, AppError> {
        self.allow(who, perm::SETTINGS_UPDATE).await?;
        Ok(ImagePermit {
            manage: self,
            who,
            image,
        })
    }

    /// Tanpa gambar terpasang, tidak ada yang berubah.
    pub async fn remove_image(&self, who: &Principal, image: ProfileImage) -> Result<(), AppError> {
        self.allow(who, perm::SETTINGS_UPDATE).await?;
        self.profiles
            .set_image(who.tenant, image, None, audit(who))
            .await?;
        Ok(())
    }
}

fn audit(who: &Principal) -> AuditEntry {
    let mut audit = AuditEntry::new(
        Actor::User(who.user),
        AuditAction::SettingsUpdate,
        Some(who.client_ip),
    );
    audit.resource_type = Some("school_profile".to_owned());
    audit
}

/// Pemasangan gambar yang sudah diotorisasi.
pub struct ImagePermit<'a, P, S, A> {
    manage: &'a ManageSchoolProfile<P, S, A>,
    who: &'a Principal,
    image: ProfileImage,
}

impl<P: SchoolProfileStore, S: ObjectStorage, A: Authorizer> ImagePermit<'_, P, S, A> {
    /// Memeriksa dan menyimpan gambar, lalu memasangnya. Bila pemasangan gagal, objek dihapus lagi.
    pub async fn store<B: ByteSource>(
        self,
        upload: MediaUpload<B>,
    ) -> Result<SchoolProfile, AppError> {
        let Self { manage, who, image } = self;
        let accepted = Accepted {
            category: image.category(),
            max_bytes: MAX_PROFILE_IMAGE_BYTES,
            detect: MediaFormat::detect_photo,
        };
        let asset = put_upload(&manage.storage, who, accepted, upload).await?;
        let saved = manage
            .profiles
            .set_image(who.tenant, image, Some(&asset), audit(who))
            .await;
        if saved.is_err() {
            remove_object(&manage.storage, &asset.storage_key).await;
        }
        Ok(saved?)
    }
}
