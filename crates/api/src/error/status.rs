//! Status HTTP per variant `AppError` (BE §7.1–7.2, ADR-0001).

use axum::http::StatusCode;
use shared::error::AppError;

pub(super) fn of(err: &AppError) -> StatusCode {
    match err {
        AppError::Validation { .. } => StatusCode::UNPROCESSABLE_ENTITY,
        AppError::NotFound { .. } => StatusCode::NOT_FOUND,
        AppError::Forbidden { .. } => StatusCode::FORBIDDEN,
        AppError::Conflict { .. } => StatusCode::CONFLICT,
        AppError::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
        AppError::Unauthorized { .. } => StatusCode::UNAUTHORIZED,
        AppError::Gone => StatusCode::GONE,
        AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use serde_json::Value;
    use shared::error::{
        AppError, ConflictCode, DenyReason, ErrorCode, RateLimitCode, UnauthorizedCode,
        ValidationCode,
    };

    use super::of;

    /// Satu contoh `AppError` untuk setiap kode yang bisa menjadi respons galat.
    pub(crate) fn samples() -> Vec<AppError> {
        let mut all: Vec<AppError> = Vec::new();
        all.extend(
            ValidationCode::ALL
                .iter()
                .map(|&code| AppError::Validation {
                    code,
                    fields: vec![],
                    details: Value::Null,
                }),
        );
        all.extend(DenyReason::ALL.iter().map(|&reason| AppError::Forbidden {
            reason,
            details: Value::Null,
        }));
        all.extend(ConflictCode::ALL.iter().map(|&code| AppError::Conflict {
            code,
            details: Value::Null,
        }));
        all.extend(
            RateLimitCode::ALL
                .iter()
                .map(|&code| AppError::RateLimited {
                    code,
                    retry_after: 60,
                    details: serde_json::Value::Null,
                }),
        );
        all.extend(
            UnauthorizedCode::ALL
                .iter()
                .map(|&code| AppError::Unauthorized { code }),
        );
        all.push(AppError::not_found("exam"));
        all.push(AppError::Gone);
        all.push(AppError::internal("uji"));
        all
    }

    /// Tabel BE §7.2 (ditambah ADR-0001), ditulis ulang di sini sebagai acuan independen.
    fn expected(code: ErrorCode) -> u16 {
        match code.as_str() {
            "validation_failed" | "token_invalid" | "missing_answer_key" | "duplicate_options" => {
                422
            }
            "not_found" => 404,
            "forbidden"
            | "tenant_suspended"
            | "account_locked"
            | "account_blocked_violation"
            | "account_in_use"
            | "device_approval_pending"
            | "login_reset_pending"
            | "login_reset_unavailable"
            | "device_request_rejected"
            | "mfa_required" => 403,
            "constraint_violation"
            | "exam_not_open"
            | "time_over"
            | "invalid_transition"
            | "no_time_left"
            | "package_locked"
            | "duplicates"
            | "idempotency_conflict" => 409,
            "tenant_mismatch"
            | "token_expired"
            | "session_revoked"
            | "invalid_credentials"
            | "ws_ticket_invalid" => 401,
            "token_rate_limited" | "quota_exceeded" => 429,
            "tenant_terminated" => 410,
            "internal_error" => 500,
            other => panic!("kode tanpa status di tabel: {other}"),
        }
    }

    #[test]
    fn status_matches_catalog_for_every_code() {
        let samples = samples();
        assert_eq!(
            samples.len(),
            ErrorCode::ALL.len() - 1,
            "semua kode kecuali stale_write"
        );
        for err in &samples {
            assert_eq!(
                of(err).as_u16(),
                expected(err.code()),
                "{}",
                err.code().as_str()
            );
        }
    }
}
