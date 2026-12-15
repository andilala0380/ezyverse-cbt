//! Query string request. Query yang tidak dapat dibaca dijawab `validation_failed` dalam amplop galat
//! BE §7.1, bukan teks bawaan axum.

use axum::extract::{FromRequestParts, Query};
use axum::http::request::Parts;
use serde::de::DeserializeOwned;
use shared::error::AppError;

use crate::error::ApiError;

pub struct QueryParams<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequestParts<S> for QueryParams<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| QueryParams(value))
            .map_err(|_| AppError::validation(Vec::new()).into())
    }
}
