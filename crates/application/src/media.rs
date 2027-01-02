//! Upload media soal (PRD QB-06; BE §14; Q-116, Q-117). Diotorisasi dengan `questions:create`
//! pada tenant sebelum body dibaca. Jenis berkas ditentukan dari chunk pertama; berkas mengalir ke
//! object storage tanpa pernah dimuat utuh ke memori, dan dihentikan begitu melewati
//! [`MAX_MEDIA_BYTES`].
//!
//! Unduh media lewat URL bertanda tangan (BE §14; Q-123): [`DownloadMedia`].

use domain::authz::catalog::perm;
use domain::media::{
    self, ByteRange, MAX_MEDIA_BYTES, MediaAssetId, MediaCategory, MediaFormat, RangeRequest,
    SNIFF_BYTES,
};
use domain::tenant::TenantId;
use shared::error::{AppError, FieldError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::media_url::MediaUrls;
use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::storage::{
    ByteSource, MediaAsset, MediaAssetStore, NewMediaAsset, ObjectStorage, PutError,
    StoragePortError, StreamError,
};
use crate::upload_job::remove_object;

impl From<StoragePortError> for AppError {
    fn from(err: StoragePortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama field multipart berkas (Q-116).
pub const FILE_FIELD: &str = "file";

/// `422 validation_failed` pada field [`FILE_FIELD`]: `required`, `too_large`, atau
/// `type_not_allowed` (Q-116).
pub fn file_rejected(code: &str) -> AppError {
    AppError::validation(vec![FieldError {
        field: FILE_FIELD.to_owned(),
        code: code.to_owned(),
    }])
}

/// Berkas yang sedang diunggah: nama asal dari klien (hanya untuk tampilan) dan isinya.
pub struct MediaUpload<B> {
    pub original_name: Option<String>,
    pub body: B,
}

pub struct UploadMedia<S, M, A> {
    storage: S,
    assets: M,
    authorizer: A,
}

impl<S: ObjectStorage, M: MediaAssetStore, A: Authorizer> UploadMedia<S, M, A> {
    pub fn new(storage: S, assets: M, authorizer: A) -> Self {
        Self {
            storage,
            assets,
            authorizer,
        }
    }

    /// Langkah pertama: otorisasi, sebelum body request dibaca atau diperiksa.
    pub async fn permit<'a>(
        &'a self,
        who: &'a Principal,
    ) -> Result<MediaPermit<'a, S, M, A>, AppError> {
        self.authorizer
            .authorize(who, perm::QUESTIONS_CREATE, &Resource::tenant(who.tenant))
            .await?;
        Ok(MediaPermit { upload: self, who })
    }
}

/// Upload yang sudah diotorisasi untuk satu pengguna.
pub struct MediaPermit<'a, S, M, A> {
    upload: &'a UploadMedia<S, M, A>,
    who: &'a Principal,
}

impl<S: ObjectStorage, M: MediaAssetStore, A: Authorizer> MediaPermit<'_, S, M, A> {
    /// Memeriksa jenis berkas, menyimpannya di `tenants/{tenant_id}/media/{id}.{ext}`, lalu
    /// mencatatnya di `media_assets`. Bila pencatatan gagal, objek dihapus lagi.
    pub async fn store<B: ByteSource>(
        self,
        upload: MediaUpload<B>,
    ) -> Result<MediaAsset, AppError> {
        let accepted = Accepted {
            category: MediaCategory::Media,
            max_bytes: MAX_MEDIA_BYTES,
            detect: MediaFormat::detect,
        };
        let storage = &self.upload.storage;
        let asset = put_upload(storage, self.who, accepted, upload).await?;
        let stored = self.upload.assets.insert(self.who.tenant, &asset).await;
        if stored.is_err() {
            remove_object(storage, &asset.storage_key).await;
        }
        Ok(stored?)
    }
}

/// Berkas yang diterima satu tempat unggah.
pub(crate) struct Accepted {
    pub category: MediaCategory,
    pub max_bytes: u64,
    /// Format dari byte awal berkas; `None` bila tidak diterima.
    pub detect: fn(&[u8]) -> Option<MediaFormat>,
}

/// Memeriksa jenis berkas lalu mengalirkannya ke `tenants/{tenant_id}/{kategori}/{id}.{ext}`.
/// Pemanggil mencatat hasilnya di `media_assets` dan menghapus objeknya bila pencatatan gagal.
pub(crate) async fn put_upload<S: ObjectStorage, B: ByteSource>(
    storage: &S,
    who: &Principal,
    accepted: Accepted,
    upload: MediaUpload<B>,
) -> Result<NewMediaAsset, AppError> {
    let MediaUpload {
        original_name,
        mut body,
    } = upload;
    let Accepted {
        category,
        max_bytes,
        detect,
    } = accepted;
    let head = sniff(&mut body, max_bytes).await?;
    if head.is_empty() {
        return Err(file_rejected("required"));
    }
    let format = detect(&head).ok_or_else(|| file_rejected("type_not_allowed"))?;
    let id = MediaAssetId::from_uuid(Uuid::now_v7());
    let key = media::storage_key(who.tenant, category, id, format);
    let source = Limited {
        head: Some(head),
        body,
        seen: 0,
        max: max_bytes,
    };
    let size_bytes = match storage.put_stream(&key, format.content_type, source).await {
        Ok(size) => size,
        Err(PutError::Source(error)) => return Err(stream_rejected(error)),
        Err(PutError::Storage(error)) => return Err(error.into()),
    };
    Ok(NewMediaAsset {
        id,
        category,
        format,
        size_bytes,
        storage_key: key,
        original_name: media::original_name(original_name.as_deref()),
        created_by: who.user,
    })
}

fn stream_rejected(error: StreamError) -> AppError {
    match error {
        StreamError::TooLarge => file_rejected("too_large"),
        // Body multipart rusak atau terputus, sama dengan body JSON yang tidak terbaca.
        StreamError::Broken(source) => {
            tracing::debug!(error = %source, "body upload media gagal dibaca");
            AppError::validation(Vec::new())
        }
    }
}

/// Membaca chunk awal sampai [`SNIFF_BYTES`] atau akhir berkas.
async fn sniff<B: ByteSource>(body: &mut B, max: u64) -> Result<Vec<u8>, AppError> {
    let mut head = Vec::new();
    while head.len() < SNIFF_BYTES {
        match body.next_chunk().await.map_err(stream_rejected)? {
            Some(chunk) => head.extend_from_slice(&chunk),
            None => break,
        }
        if head.len() as u64 > max {
            return Err(file_rejected("too_large"));
        }
    }
    Ok(head)
}

/// Mengalirkan chunk awal yang sudah dibaca, lalu sisa body; gagal [`StreamError::TooLarge`]
/// begitu jumlahnya melewati `max`.
struct Limited<B> {
    head: Option<Vec<u8>>,
    body: B,
    seen: u64,
    max: u64,
}

impl<B: ByteSource> ByteSource for Limited<B> {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        let chunk = match self.head.take() {
            Some(head) => Some(head),
            None => self.body.next_chunk().await?,
        };
        if let Some(chunk) = &chunk {
            self.seen += chunk.len() as u64;
            if self.seen > self.max {
                return Err(StreamError::TooLarge);
            }
        }
        Ok(chunk)
    }
}

/// Parameter request unduhan: `exp` dan `sig` dari query (kosong bila tidak ada) dan header
/// `Range`.
#[derive(Debug, Clone, Copy)]
pub struct MediaQuery<'a> {
    pub exp: &'a str,
    pub sig: &'a str,
    pub range: Option<&'a str>,
}

/// Isi respons unduhan.
pub enum MediaBody<R> {
    /// Berkas utuh (`200`).
    Full(R),
    /// Satu rentang (`206`).
    Partial(ByteRange, R),
    /// Rentang di luar ukuran berkas (`416`), tanpa isi.
    Unsatisfiable,
}

/// Media yang siap dikirim.
pub struct MediaDownload<R> {
    pub format: MediaFormat,
    pub size_bytes: u64,
    /// Batas berlaku URL, untuk `Cache-Control: private, max-age=…`.
    pub expires_at: OffsetDateTime,
    pub body: MediaBody<R>,
}

/// Unduhan media lewat URL bertanda tangan (BE §14; Q-123). Tenant diambil dari host request.
/// Semua kegagalan (tanda tangan salah atau kedaluwarsa, tanda tangan untuk tenant atau media
/// lain, media tidak ada atau terhapus) dijawab `not_found` yang sama.
pub struct DownloadMedia<S, M> {
    storage: S,
    assets: M,
    urls: MediaUrls,
}

impl<S: ObjectStorage, M: MediaAssetStore> DownloadMedia<S, M> {
    pub fn new(storage: S, assets: M, urls: MediaUrls) -> Self {
        Self {
            storage,
            assets,
            urls,
        }
    }

    pub async fn open(
        &self,
        tenant: TenantId,
        media: MediaAssetId,
        query: MediaQuery<'_>,
        now: OffsetDateTime,
    ) -> Result<MediaDownload<S::Reader>, AppError> {
        let not_found = || AppError::not_found("media");
        let expires_at = self
            .urls
            .verify(tenant, media, query.exp, query.sig, now)
            .ok_or_else(not_found)?;
        let stored = self
            .assets
            .find(tenant, media)
            .await?
            .ok_or_else(not_found)?;
        let reader = match media::byte_range(query.range, stored.size_bytes) {
            RangeRequest::Unsatisfiable => {
                return Ok(MediaDownload {
                    format: stored.format,
                    size_bytes: stored.size_bytes,
                    expires_at,
                    body: MediaBody::Unsatisfiable,
                });
            }
            RangeRequest::Full => self
                .storage
                .get_stream(&stored.storage_key)
                .await?
                .map(MediaBody::Full),
            RangeRequest::Partial(range) => self
                .storage
                .get_range(&stored.storage_key, range)
                .await?
                .map(|reader| MediaBody::Partial(range, reader)),
        };
        let Some(body) = reader else {
            tracing::warn!(media_id = %media, "objek media tidak ada di object storage");
            return Err(not_found());
        };
        Ok(MediaDownload {
            format: stored.format,
            size_bytes: stored.size_bytes,
            expires_at,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::identity::{SessionId, UserId};
    use domain::tenant::TenantId;
    use serde_json::json;
    use shared::error::DenyReason;
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::{Action, EffectivePermissions};
    use crate::ports::storage::{ObjectInfo, StoredMedia};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const GURU: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01";

    #[derive(Default)]
    struct Fake {
        allow: bool,
        fail_insert: bool,
        authorized: Mutex<Vec<&'static str>>,
        /// Kunci, `Content-Type`, dan isi objek yang tersimpan.
        objects: Mutex<Vec<(String, String, Vec<u8>)>>,
        deleted: Mutex<Vec<String>>,
        inserted: Mutex<Vec<NewMediaAsset>>,
        /// Hasil `find` dan isi objek yang diunduh.
        stored: Option<StoredMedia>,
        object: Option<Vec<u8>>,
        found: Mutex<Vec<(TenantId, MediaAssetId)>>,
        reads: Mutex<Vec<(String, Option<ByteRange>)>>,
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<(), AppError> {
            assert_eq!(resource, &Resource::tenant(TENANT));
            self.authorized.lock().unwrap().push(action.key);
            if self.allow {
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

    /// Isi objek, dikirim sebagai satu chunk.
    struct Once(Option<Vec<u8>>);

    impl ByteSource for Once {
        async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
            Ok(self.0.take())
        }
    }

    impl ObjectStorage for &Fake {
        type Reader = Once;

        async fn put_stream<B: ByteSource>(
            &self,
            key: &str,
            content_type: &str,
            mut body: B,
        ) -> Result<u64, PutError> {
            let mut data = Vec::new();
            while let Some(chunk) = body.next_chunk().await.map_err(PutError::Source)? {
                data.extend_from_slice(&chunk);
            }
            let size = data.len() as u64;
            self.objects
                .lock()
                .unwrap()
                .push((key.to_owned(), content_type.to_owned(), data));
            Ok(size)
        }

        async fn get_stream(&self, key: &str) -> Result<Option<Once>, StoragePortError> {
            self.reads.lock().unwrap().push((key.to_owned(), None));
            Ok(self.object.clone().map(|data| Once(Some(data))))
        }

        async fn get_range(
            &self,
            key: &str,
            range: ByteRange,
        ) -> Result<Option<Once>, StoragePortError> {
            self.reads
                .lock()
                .unwrap()
                .push((key.to_owned(), Some(range)));
            Ok(self.object.as_ref().map(|data| {
                Once(Some(
                    data[range.start as usize..=range.end as usize].to_vec(),
                ))
            }))
        }

        async fn delete(&self, key: &str) -> Result<(), StoragePortError> {
            self.deleted.lock().unwrap().push(key.to_owned());
            Ok(())
        }

        async fn head(&self, _: &str) -> Result<Option<ObjectInfo>, StoragePortError> {
            Ok(None)
        }
    }

    impl MediaAssetStore for &Fake {
        async fn insert(
            &self,
            _: TenantId,
            asset: &NewMediaAsset,
        ) -> Result<MediaAsset, StoragePortError> {
            if self.fail_insert {
                return Err(StoragePortError::new("insert gagal"));
            }
            self.inserted.lock().unwrap().push(asset.clone());
            Ok(MediaAsset {
                id: asset.id,
                format: asset.format,
                size_bytes: asset.size_bytes,
                original_name: asset.original_name.clone(),
                created_at: OffsetDateTime::UNIX_EPOCH,
            })
        }

        async fn find(
            &self,
            tenant: TenantId,
            id: MediaAssetId,
        ) -> Result<Option<StoredMedia>, StoragePortError> {
            self.found.lock().unwrap().push((tenant, id));
            Ok(self.stored.clone())
        }
    }

    /// Body yang dihasilkan per chunk tanpa menyimpan seluruh isinya.
    struct Generated {
        first: Option<Vec<u8>>,
        chunk: usize,
        remaining: u64,
        read: u64,
    }

    impl Generated {
        fn new(first: &[u8], total: u64, chunk: usize) -> Self {
            Self {
                first: Some(first.to_vec()),
                chunk,
                remaining: total - first.len() as u64,
                read: 0,
            }
        }
    }

    impl ByteSource for Generated {
        async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
            if let Some(first) = self.first.take() {
                self.read += first.len() as u64;
                return Ok(Some(first));
            }
            if self.remaining == 0 {
                return Ok(None);
            }
            let len = self.remaining.min(self.chunk as u64);
            self.remaining -= len;
            self.read += len;
            Ok(Some(vec![0; len as usize]))
        }
    }

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: GURU,
            session: SessionId::from_uuid(Uuid::from_u128(3)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn allowed() -> Fake {
        Fake {
            allow: true,
            ..Fake::default()
        }
    }

    async fn store<B: ByteSource>(
        fake: &Fake,
        name: Option<&str>,
        body: B,
    ) -> Result<MediaAsset, AppError> {
        let usecase = UploadMedia::new(fake, fake, fake);
        let who = principal();
        let permit = usecase.permit(&who).await?;
        permit
            .store(MediaUpload {
                original_name: name.map(str::to_owned),
                body,
            })
            .await
    }

    fn field_code(error: &AppError) -> Option<(String, String)> {
        match error {
            AppError::Validation { fields, .. } => fields
                .first()
                .map(|field| (field.field.clone(), field.code.clone())),
            _ => None,
        }
    }

    #[tokio::test]
    async fn png_disimpan_dengan_kunci_tenant_dan_dicatat() {
        let fake = allowed();
        let mut content = PNG.to_vec();
        content.extend_from_slice(&[7; 20_000]);
        let asset = store(
            &fake,
            Some("  soal 1.png "),
            Generated::new(&content, content.len() as u64, 1000),
        )
        .await
        .expect("tersimpan");
        assert_eq!(asset.format.ext, "png");
        assert_eq!(asset.size_bytes, content.len() as u64);
        assert_eq!(asset.original_name.as_deref(), Some("soal 1.png"));
        let objects = fake.objects.lock().unwrap();
        let (key, content_type, data) = &objects[0];
        assert_eq!(key, &format!("tenants/{TENANT}/media/{}.png", asset.id));
        assert_eq!(content_type, "image/png");
        assert_eq!(data.len(), content.len());
        assert_eq!(&data[..PNG.len()], PNG);
        let inserted = fake.inserted.lock().unwrap();
        assert_eq!(inserted[0].storage_key, *key);
        assert_eq!(inserted[0].created_by, GURU);
        assert_eq!(*fake.authorized.lock().unwrap(), vec!["questions:create"]);
    }

    #[tokio::test]
    async fn tanpa_izin_ditolak_sebelum_body_dibaca() {
        let fake = Fake::default();
        let body = Generated::new(PNG, PNG.len() as u64, 10);
        let error = store(&fake, None, body).await.expect_err("ditolak");
        assert!(matches!(error, AppError::Forbidden { .. }));
        assert!(fake.objects.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn jenis_tidak_diizinkan_dan_kosong_ditolak_tanpa_objek() {
        let fake = allowed();
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
        let error = store(
            &fake,
            Some("a.png"),
            Generated::new(svg, svg.len() as u64, 8),
        )
        .await
        .expect_err("ditolak");
        assert_eq!(
            field_code(&error),
            Some(("file".into(), "type_not_allowed".into()))
        );
        let error = store(&fake, None, Generated::new(b"", 0, 8))
            .await
            .expect_err("ditolak");
        assert_eq!(field_code(&error), Some(("file".into(), "required".into())));
        assert!(fake.objects.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn di_atas_100_mb_ditolak_saat_mengalir() {
        let fake = allowed();
        let body = Generated::new(PNG, MAX_MEDIA_BYTES + 1, 1 << 20);
        let error = store(&fake, None, body).await.expect_err("ditolak");
        assert_eq!(
            field_code(&error),
            Some(("file".into(), "too_large".into()))
        );
        assert!(fake.objects.lock().unwrap().is_empty());
        assert!(fake.inserted.lock().unwrap().is_empty());

        let exact = allowed();
        let asset = store(&exact, None, Generated::new(PNG, MAX_MEDIA_BYTES, 1 << 20))
            .await
            .expect("tepat 100 MB diterima");
        assert_eq!(asset.size_bytes, MAX_MEDIA_BYTES);
    }

    #[tokio::test]
    async fn pencatatan_gagal_menghapus_objek() {
        let fake = Fake {
            allow: true,
            fail_insert: true,
            ..Fake::default()
        };
        let error = store(&fake, None, Generated::new(PNG, PNG.len() as u64, 8))
            .await
            .expect_err("gagal");
        assert!(matches!(error, AppError::Internal(_)));
        let key = fake.objects.lock().unwrap()[0].0.clone();
        assert_eq!(*fake.deleted.lock().unwrap(), vec![key]);
    }

    const MEDIA: MediaAssetId = MediaAssetId::from_uuid(Uuid::from_u128(9));
    const KEY: &str = "tenants/t/media/m.png";

    fn urls() -> MediaUrls {
        MediaUrls::new(b"rahasia-media-0123456789abcdefghij").unwrap()
    }

    fn now() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
    }

    fn downloadable(data: &[u8]) -> Fake {
        Fake {
            stored: Some(StoredMedia {
                format: FORMATS_PNG,
                size_bytes: data.len() as u64,
                storage_key: KEY.to_owned(),
            }),
            object: Some(data.to_vec()),
            ..Fake::default()
        }
    }

    const FORMATS_PNG: MediaFormat = media::FORMATS[0];

    /// `(exp, sig)` URL staf untuk `MEDIA` di `TENANT`.
    fn signed() -> (String, String) {
        let url = urls().for_staff(TENANT, MEDIA, now()).url;
        let query = url.split_once('?').unwrap().1;
        let (exp, sig) = query.split_once('&').unwrap();
        (exp[4..].to_owned(), sig[4..].to_owned())
    }

    async fn open(
        fake: &Fake,
        tenant: TenantId,
        exp: &str,
        sig: &str,
        range: Option<&str>,
    ) -> Result<MediaDownload<Once>, AppError> {
        DownloadMedia::new(fake, fake, urls())
            .open(tenant, MEDIA, MediaQuery { exp, sig, range }, now())
            .await
    }

    async fn content(body: MediaBody<Once>) -> (Option<ByteRange>, Vec<u8>) {
        let (range, mut reader) = match body {
            MediaBody::Full(reader) => (None, reader),
            MediaBody::Partial(range, reader) => (Some(range), reader),
            MediaBody::Unsatisfiable => panic!("tanpa isi"),
        };
        let mut data = Vec::new();
        while let Some(chunk) = reader.next_chunk().await.unwrap() {
            data.extend_from_slice(&chunk);
        }
        (range, data)
    }

    #[tokio::test]
    async fn url_sah_mengunduh_berkas_utuh() {
        let fake = downloadable(b"0123456789");
        let (exp, sig) = signed();
        let download = open(&fake, TENANT, &exp, &sig, None)
            .await
            .expect("terunduh");
        assert_eq!(download.format.content_type, "image/png");
        assert_eq!(download.size_bytes, 10);
        assert_eq!(download.expires_at, now() + time::Duration::minutes(60));
        assert_eq!(content(download.body).await, (None, b"0123456789".to_vec()));
        assert_eq!(*fake.found.lock().unwrap(), vec![(TENANT, MEDIA)]);
        assert_eq!(*fake.reads.lock().unwrap(), vec![(KEY.to_owned(), None)]);
    }

    #[tokio::test]
    async fn range_mengunduh_sebagian_atau_ditolak() {
        let fake = downloadable(b"0123456789");
        let (exp, sig) = signed();
        let download = open(&fake, TENANT, &exp, &sig, Some("bytes=-3"))
            .await
            .expect("sebagian");
        let range = ByteRange { start: 7, end: 9 };
        assert_eq!(content(download.body).await, (Some(range), b"789".to_vec()));

        let download = open(&fake, TENANT, &exp, &sig, Some("bytes=10-"))
            .await
            .expect("di luar ukuran");
        assert!(matches!(download.body, MediaBody::Unsatisfiable));
        assert_eq!(download.size_bytes, 10);

        let download = open(&fake, TENANT, &exp, &sig, Some("bytes=0-1,4-5"))
            .await
            .expect("beberapa rentang");
        assert_eq!(content(download.body).await.0, None);
        assert_eq!(
            *fake.reads.lock().unwrap(),
            vec![(KEY.to_owned(), Some(range)), (KEY.to_owned(), None)]
        );
    }

    #[tokio::test]
    async fn semua_kegagalan_menjadi_not_found() {
        let fake = downloadable(b"0123456789");
        let (exp, sig) = signed();
        let other = TenantId::from_uuid(Uuid::from_u128(77));
        for (tenant, exp, sig) in [
            (other, exp.as_str(), sig.as_str()),
            (TENANT, "", sig.as_str()),
            (TENANT, exp.as_str(), ""),
            (TENANT, "1800000000", sig.as_str()),
        ] {
            let error = open(&fake, tenant, exp, sig, None)
                .await
                .err()
                .expect("ditolak");
            assert!(
                matches!(error, AppError::NotFound { entity: "media" }),
                "{error:?}"
            );
        }
        assert!(
            fake.found.lock().unwrap().is_empty(),
            "tanda tangan diperiksa lebih dulu"
        );

        let gone = Fake::default();
        let error = open(&gone, TENANT, &exp, &sig, None)
            .await
            .err()
            .expect("ditolak");
        assert!(matches!(error, AppError::NotFound { .. }));

        let orphan = Fake {
            object: None,
            ..downloadable(b"0123")
        };
        let error = open(&orphan, TENANT, &exp, &sig, None)
            .await
            .err()
            .expect("ditolak");
        assert!(matches!(error, AppError::NotFound { .. }));
    }
}
