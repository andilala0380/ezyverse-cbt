//! Adapter [`ObjectStorage`] S3-compatible (BE §14; ADR-0003): `aws-sdk-s3` tanpa TLS, path style,
//! upload multipart 8 MiB yang dikirim berurutan dari aliran request.

use application::ports::storage::{
    ByteSource, ObjectInfo, ObjectStorage, PutError, StoragePortError, StreamError,
};
use aws_sdk_s3::Client;
use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region};
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::types::{CompletedMultipartUpload, CompletedPart};
use domain::media::ByteRange;
use shared::config::S3Config;

/// Ukuran satu bagian upload multipart (ADR-0003). Berkas yang lebih kecil dikirim dengan satu
/// `PutObject`.
pub const PART_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone)]
pub struct S3Storage {
    client: Client,
    bucket: String,
}

impl S3Storage {
    /// Tidak menghubungi server; koneksi dibuka saat request pertama.
    pub fn new(config: &S3Config) -> Self {
        let http = aws_smithy_http_client::Builder::new().build_http();
        let credentials = Credentials::new(
            config.access_key.expose(),
            config.secret_key.expose(),
            None,
            None,
            "ezcbt",
        );
        let sdk = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .http_client(http)
            .endpoint_url(&config.endpoint)
            .region(Region::new(config.region.clone()))
            .credentials_provider(credentials)
            .force_path_style(true)
            .build();
        Self {
            client: Client::from_conf(sdk),
            bucket: config.bucket.clone(),
        }
    }

    /// `GetObject`, utuh atau dengan header `Range`; `None` bila objek tidak ada.
    async fn get_object(
        &self,
        key: &str,
        range: Option<String>,
    ) -> Result<Option<S3Reader>, StoragePortError> {
        match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .set_range(range)
            .send()
            .await
        {
            Ok(object) => Ok(Some(S3Reader { body: object.body })),
            Err(error) if error.as_service_error().is_some_and(|e| e.is_no_such_key()) => Ok(None),
            Err(error) => Err(StoragePortError::new(error)),
        }
    }

    async fn put_object(
        &self,
        key: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<(), StoragePortError> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .content_type(content_type)
            .body(ByteStream::from(body))
            .send()
            .await
            .map(|_| ())
            .map_err(StoragePortError::new)
    }
}

/// Upload multipart yang sedang berjalan. Bila dilepas sebelum selesai (galat, atau future request
/// dibatalkan karena klien memutus koneksi), upload dibatalkan dengan `AbortMultipartUpload` agar
/// bagian yang sudah terkirim tidak tertinggal di storage.
struct Multipart {
    client: Client,
    bucket: String,
    key: String,
    upload_id: Option<String>,
    parts: Vec<CompletedPart>,
}

impl Multipart {
    async fn start(storage: &S3Storage, key: &str, content_type: &str) -> Result<Self, PutError> {
        let created = storage
            .client
            .create_multipart_upload()
            .bucket(&storage.bucket)
            .key(key)
            .content_type(content_type)
            .send()
            .await
            .map_err(storage_error)?;
        let upload_id = created
            .upload_id()
            .ok_or_else(|| PutError::Storage(StoragePortError::new("upload_id tidak ada")))?;
        Ok(Self {
            client: storage.client.clone(),
            bucket: storage.bucket.clone(),
            key: key.to_owned(),
            upload_id: Some(upload_id.to_owned()),
            parts: Vec::new(),
        })
    }

    fn upload_id(&self) -> &str {
        self.upload_id.as_deref().unwrap_or_default()
    }

    async fn upload(&mut self, part: Vec<u8>) -> Result<(), PutError> {
        let number = i32::try_from(self.parts.len() + 1)
            .map_err(|_| PutError::Storage(StoragePortError::new("bagian terlalu banyak")))?;
        let uploaded = self
            .client
            .upload_part()
            .bucket(&self.bucket)
            .key(&self.key)
            .upload_id(self.upload_id())
            .part_number(number)
            .body(ByteStream::from(part))
            .send()
            .await
            .map_err(storage_error)?;
        self.parts.push(
            CompletedPart::builder()
                .part_number(number)
                .set_e_tag(uploaded.e_tag().map(str::to_owned))
                .build(),
        );
        Ok(())
    }

    async fn complete(mut self) -> Result<(), PutError> {
        let parts = std::mem::take(&mut self.parts);
        self.client
            .complete_multipart_upload()
            .bucket(&self.bucket)
            .key(&self.key)
            .upload_id(self.upload_id())
            .multipart_upload(
                CompletedMultipartUpload::builder()
                    .set_parts(Some(parts))
                    .build(),
            )
            .send()
            .await
            .map_err(storage_error)?;
        self.upload_id = None;
        Ok(())
    }
}

impl Drop for Multipart {
    fn drop(&mut self) {
        let Some(upload_id) = self.upload_id.take() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::error!(
                upload_id,
                "upload multipart tidak dapat dibatalkan tanpa runtime"
            );
            return;
        };
        let abort = self
            .client
            .abort_multipart_upload()
            .bucket(&self.bucket)
            .key(&self.key)
            .upload_id(&upload_id);
        runtime.spawn(async move {
            if let Err(error) = abort.send().await {
                tracing::error!(
                    upload_id,
                    error = %aws_sdk_s3::error::DisplayErrorContext(&error),
                    "upload multipart gagal dibatalkan"
                );
            }
        });
    }
}

fn storage_error(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> PutError {
    PutError::Storage(StoragePortError::new(error))
}

impl ObjectStorage for S3Storage {
    type Reader = S3Reader;

    async fn put_stream<B: ByteSource>(
        &self,
        key: &str,
        content_type: &str,
        mut body: B,
    ) -> Result<u64, PutError> {
        let mut buffer: Vec<u8> = Vec::new();
        let mut multipart: Option<Multipart> = None;
        let mut total: u64 = 0;
        while let Some(chunk) = body.next_chunk().await.map_err(PutError::Source)? {
            total += chunk.len() as u64;
            buffer.extend_from_slice(&chunk);
            while buffer.len() >= PART_BYTES {
                let rest = buffer.split_off(PART_BYTES);
                let part = std::mem::replace(&mut buffer, rest);
                let upload = match multipart.as_mut() {
                    Some(upload) => upload,
                    None => multipart.insert(Multipart::start(self, key, content_type).await?),
                };
                upload.upload(part).await?;
            }
        }
        match multipart {
            None => self
                .put_object(key, content_type, buffer)
                .await
                .map_err(PutError::Storage)?,
            Some(mut upload) => {
                if !buffer.is_empty() {
                    upload.upload(buffer).await?;
                }
                upload.complete().await?;
            }
        }
        Ok(total)
    }

    async fn get_stream(&self, key: &str) -> Result<Option<S3Reader>, StoragePortError> {
        self.get_object(key, None).await
    }

    async fn get_range(
        &self,
        key: &str,
        range: ByteRange,
    ) -> Result<Option<S3Reader>, StoragePortError> {
        self.get_object(key, Some(format!("bytes={}-{}", range.start, range.end)))
            .await
    }

    async fn delete(&self, key: &str) -> Result<(), StoragePortError> {
        self.client
            .delete_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .map(|_| ())
            .map_err(StoragePortError::new)
    }

    async fn head(&self, key: &str) -> Result<Option<ObjectInfo>, StoragePortError> {
        match self
            .client
            .head_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(object) => Ok(Some(ObjectInfo {
                size_bytes: object
                    .content_length()
                    .and_then(|len| u64::try_from(len).ok())
                    .unwrap_or_default(),
                content_type: object.content_type().map(str::to_owned),
            })),
            Err(error) if error.as_service_error().is_some_and(|e| e.is_not_found()) => Ok(None),
            Err(error) => Err(StoragePortError::new(error)),
        }
    }
}

/// Isi objek dari [`S3Storage::get_stream`] dan [`S3Storage::get_range`].
pub struct S3Reader {
    body: ByteStream,
}

impl ByteSource for S3Reader {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        match self.body.next().await {
            None => Ok(None),
            Some(Ok(bytes)) => Ok(Some(bytes.to_vec())),
            Some(Err(error)) => Err(StreamError::Broken(Box::new(error))),
        }
    }
}
