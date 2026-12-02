//! Amplop galat HTTP `{"code", "message", "details"}` (BE §7.1, ADR-0001).
//!
//! Handler mengembalikan [`ApiError`]; body awal memakai bahasa bawaan `id`, lalu middleware
//! [`localize_errors`] menulis ulang `message` sesuai `Accept-Language` request.

mod lang;
mod messages;
mod middleware;
mod status;

use std::error::Error as StdError;

use axum::Json;
use axum::http::HeaderValue;
use axum::http::header::RETRY_AFTER;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use shared::error::{AppError, ErrorCode};

pub use lang::Lang;
pub use middleware::localize_errors;

/// Pembungkus `AppError` agar bisa menjadi respons axum.
#[derive(Debug)]
pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(err: AppError) -> Self {
        Self(err)
    }
}

/// Bagian amplop yang tidak bergantung bahasa; dititipkan di extension respons untuk middleware.
#[derive(Clone, Debug)]
struct ErrorParts {
    code: ErrorCode,
    details: Value,
}

impl ErrorParts {
    fn envelope(&self, lang: Lang) -> Value {
        json!({
            "code": self.code.as_str(),
            "message": messages::message(self.code, lang),
            "details": self.details,
        })
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let err = self.0;
        if let AppError::Internal(source) = &err {
            // Detail internal hanya ke log, tidak pernah ke body (BE §7.1).
            tracing::error!(error = %error_chain(source.as_ref()), "galat internal");
        }
        let parts = ErrorParts {
            code: err.code(),
            details: err.public_details(),
        };
        let mut response =
            (status::of(&err), Json(parts.envelope(Lang::default()))).into_response();
        if let AppError::RateLimited { retry_after, .. } = err {
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(retry_after));
        }
        response.extensions_mut().insert(parts);
        response
    }
}

fn error_chain(err: &(dyn StdError + 'static)) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}
