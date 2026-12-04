//! Body JSON request. Body yang bukan `application/json` (PRD 10.2: `text/plain` ditolak) atau
//! tidak dapat dibaca dijawab `validation_failed` dalam amplop galat BE §7.1, bukan teks bawaan
//! axum.

use axum::body::Bytes;
use axum::extract::{FromRequest, Request};
use axum::http::header::CONTENT_TYPE;
use serde::de::DeserializeOwned;
use shared::error::AppError;

use crate::error::ApiError;

pub struct JsonBody<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for JsonBody<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let is_json = req
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
        if !is_json {
            return Err(AppError::validation(Vec::new()).into());
        }
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(|_| ApiError::from(AppError::validation(Vec::new())))?;
        serde_json::from_slice(&bytes)
            .map(JsonBody)
            .map_err(|_| AppError::validation(Vec::new()).into())
    }
}
