//! Bagian bersama rute unggah `multipart/form-data` (media, import siswa): isi field dialirkan
//! sebagai [`ByteSource`] dan galat multipart dipetakan ke `validation_failed` field `file`.

use application::media::file_rejected;
use application::ports::storage::{ByteSource, StreamError};
use axum::extract::Request;
use axum::extract::multipart::{Field, MultipartError};
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use shared::error::AppError;

use crate::error::ApiError;

/// Ruang untuk batas dan header bagian multipart di atas isi berkas.
pub const MULTIPART_OVERHEAD_BYTES: u64 = 1024 * 1024;

/// Isi satu field multipart sebagai [`ByteSource`].
pub struct FieldSource<'a>(pub Field<'a>);

impl ByteSource for FieldSource<'_> {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        match self.0.chunk().await {
            Ok(chunk) => Ok(chunk.map(Vec::from)),
            Err(error) => Err(stream_error(error)),
        }
    }
}

fn stream_error(error: MultipartError) -> StreamError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        StreamError::TooLarge
    } else {
        StreamError::Broken(Box::new(error))
    }
}

/// Galat saat membaca kerangka multipart: melewati batas body → `too_large`, rusak → `422` tanpa field.
pub fn multipart_rejected(error: MultipartError) -> ApiError {
    match stream_error(error) {
        StreamError::TooLarge => file_rejected("too_large").into(),
        StreamError::Broken(_) => AppError::validation(Vec::new()).into(),
    }
}

/// `Content-Length` yang sudah melewati `limit`; request seperti itu ditolak tanpa dibaca.
pub fn declared_too_large(request: &Request, limit: u64) -> bool {
    request
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|length| length > limit)
}
