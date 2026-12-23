//! `AppError` dan katalog kode galat (BE §7, diubah ADR-0001).
//!
//! Setiap variant `AppError` membawa enum kodenya sendiri, sehingga variant (yang menentukan
//! status HTTP) dan kode tidak bisa tertukar. Semua kode juga terdaftar di [`ErrorCode`], satu
//! daftar datar yang dipakai katalog pesan di lapisan `api`.

use std::error::Error as StdError;

use serde::Serialize;
use serde_json::{Value, json};

macro_rules! error_codes {
    ($($variant:ident => $code:literal),+ $(,)?) => {
        /// Semua kode galat BE §7.2 ditambah `internal_error` dan `tenant_terminated` (ADR-0001) serta
        /// `ws_ticket_invalid` (Q-085).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ErrorCode { $($variant),+ }

        impl ErrorCode {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $code),+ }
            }
        }
    };
}

error_codes! {
    ValidationFailed => "validation_failed",
    NotFound => "not_found",
    Forbidden => "forbidden",
    ConstraintViolation => "constraint_violation",
    TenantMismatch => "tenant_mismatch",
    TokenExpired => "token_expired",
    SessionRevoked => "session_revoked",
    TenantSuspended => "tenant_suspended",
    InvalidCredentials => "invalid_credentials",
    AccountLocked => "account_locked",
    AccountBlockedViolation => "account_blocked_violation",
    AccountInUse => "account_in_use",
    DeviceApprovalPending => "device_approval_pending",
    LoginResetPending => "login_reset_pending",
    LoginResetUnavailable => "login_reset_unavailable",
    DeviceRequestRejected => "device_request_rejected",
    TokenInvalid => "token_invalid",
    TokenRateLimited => "token_rate_limited",
    ExamNotOpen => "exam_not_open",
    TimeOver => "time_over",
    InvalidTransition => "invalid_transition",
    NoTimeLeft => "no_time_left",
    PackageLocked => "package_locked",
    Duplicates => "duplicates",
    MissingAnswerKey => "missing_answer_key",
    DuplicateOptions => "duplicate_options",
    QuotaExceeded => "quota_exceeded",
    MfaRequired => "mfa_required",
    IdempotencyConflict => "idempotency_conflict",
    StaleWrite => "stale_write",
    InternalError => "internal_error",
    TenantTerminated => "tenant_terminated",
    WsTicketInvalid => "ws_ticket_invalid",
}

/// Enum kode milik satu variant `AppError`; nama variant-nya sama dengan di [`ErrorCode`].
macro_rules! code_subset {
    ($(#[$meta:meta])* $name:ident { $($variant:ident),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn code(self) -> ErrorCode {
                match self { $(Self::$variant => ErrorCode::$variant),+ }
            }
        }
    };
}

code_subset! {
    /// Kode 422.
    ValidationCode { ValidationFailed, TokenInvalid, MissingAnswerKey, DuplicateOptions }
}

code_subset! {
    /// Kode 403: penolakan otorisasi (`Forbidden`) dan penolakan karena status akun/tenant.
    DenyReason {
        Forbidden,
        TenantSuspended,
        AccountLocked,
        AccountBlockedViolation,
        AccountInUse,
        DeviceApprovalPending,
        LoginResetPending,
        LoginResetUnavailable,
        DeviceRequestRejected,
        MfaRequired,
    }
}

code_subset! {
    /// Kode 409.
    ConflictCode {
        ConstraintViolation,
        ExamNotOpen,
        TimeOver,
        InvalidTransition,
        NoTimeLeft,
        PackageLocked,
        Duplicates,
        IdempotencyConflict,
    }
}

code_subset! {
    /// Kode 429.
    RateLimitCode { TokenRateLimited, QuotaExceeded }
}

code_subset! {
    /// Kode 401.
    UnauthorizedCode { TenantMismatch, TokenExpired, SessionRevoked, InvalidCredentials, WsTicketInvalid }
}

/// Galat validasi satu field; dikirim ke klien sebagai `details.fields` (FE §17).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FieldError {
    pub field: String,
    pub code: String,
}

/// Galat aplikasi (BE §7.1, ADR-0001). `Display` hanya memuat kode, tidak pernah detail internal.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// 422
    #[error("{}", code.code().as_str())]
    Validation {
        code: ValidationCode,
        fields: Vec<FieldError>,
        details: Value,
    },
    /// 404 `not_found`
    #[error("not_found")]
    NotFound { entity: &'static str },
    /// 403
    #[error("{}", reason.code().as_str())]
    Forbidden { reason: DenyReason, details: Value },
    /// 409
    #[error("{}", code.code().as_str())]
    Conflict { code: ConflictCode, details: Value },
    /// 429
    #[error("{}", code.code().as_str())]
    RateLimited {
        code: RateLimitCode,
        retry_after: u32,
        details: Value,
    },
    /// 401
    #[error("{}", code.code().as_str())]
    Unauthorized { code: UnauthorizedCode },
    /// 410 `tenant_terminated` (BE §5.2 langkah 7)
    #[error("tenant_terminated")]
    Gone,
    /// 500 `internal_error`; penyebabnya hanya untuk log.
    #[error("internal_error")]
    Internal(#[source] Box<dyn StdError + Send + Sync>),
}

impl AppError {
    pub fn not_found(entity: &'static str) -> Self {
        Self::NotFound { entity }
    }

    /// `validation_failed` dengan daftar field.
    pub fn validation(fields: Vec<FieldError>) -> Self {
        Self::Validation {
            code: ValidationCode::ValidationFailed,
            fields,
            details: Value::Null,
        }
    }

    pub fn internal(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self::Internal(source.into())
    }

    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Validation { code, .. } => code.code(),
            Self::NotFound { .. } => ErrorCode::NotFound,
            Self::Forbidden { reason, .. } => reason.code(),
            Self::Conflict { code, .. } => code.code(),
            Self::RateLimited { code, .. } => code.code(),
            Self::Unauthorized { code } => code.code(),
            Self::Gone => ErrorCode::TenantTerminated,
            Self::Internal(_) => ErrorCode::InternalError,
        }
    }

    /// Isi `details` yang aman dikirim ke klien; selalu objek JSON, kosong untuk galat 500.
    pub fn public_details(&self) -> Value {
        let mut details = match self {
            Self::Validation { details, .. }
            | Self::Forbidden { details, .. }
            | Self::Conflict { details, .. }
            | Self::RateLimited { details, .. } => object_or_empty(details),
            Self::NotFound { entity } => json!({ "entity": entity }),
            Self::Unauthorized { .. } | Self::Gone | Self::Internal(_) => {
                json!({})
            }
        };
        if let (Self::Validation { fields, .. }, Value::Object(map)) = (self, &mut details) {
            map.insert("fields".to_owned(), json!(fields));
        }
        details
    }
}

/// `details` di amplop galat selalu objek (BE §7.1); nilai selain objek diganti objek kosong.
fn object_or_empty(details: &Value) -> Value {
    match details {
        Value::Object(_) => details.clone(),
        _ => json!({}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kode BE §7.2 ditambah dua kode ADR-0001 dan `ws_ticket_invalid` (Q-085), persis.
    const CATALOG: [&str; 33] = [
        "validation_failed",
        "not_found",
        "forbidden",
        "constraint_violation",
        "tenant_mismatch",
        "token_expired",
        "session_revoked",
        "tenant_suspended",
        "invalid_credentials",
        "account_locked",
        "account_blocked_violation",
        "account_in_use",
        "device_approval_pending",
        "login_reset_pending",
        "login_reset_unavailable",
        "device_request_rejected",
        "token_invalid",
        "token_rate_limited",
        "exam_not_open",
        "time_over",
        "invalid_transition",
        "no_time_left",
        "package_locked",
        "duplicates",
        "missing_answer_key",
        "duplicate_options",
        "quota_exceeded",
        "mfa_required",
        "idempotency_conflict",
        "stale_write",
        "internal_error",
        "tenant_terminated",
        "ws_ticket_invalid",
    ];

    #[test]
    fn error_code_matches_catalog() {
        let codes: Vec<_> = ErrorCode::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(codes, CATALOG);
    }

    #[test]
    fn every_code_except_stale_write_belongs_to_exactly_one_variant() {
        let mut covered: Vec<ErrorCode> = Vec::new();
        covered.extend(ValidationCode::ALL.iter().map(|c| c.code()));
        covered.extend(DenyReason::ALL.iter().map(|c| c.code()));
        covered.extend(ConflictCode::ALL.iter().map(|c| c.code()));
        covered.extend(RateLimitCode::ALL.iter().map(|c| c.code()));
        covered.extend(UnauthorizedCode::ALL.iter().map(|c| c.code()));
        covered.extend([
            ErrorCode::NotFound,
            ErrorCode::TenantTerminated,
            ErrorCode::InternalError,
        ]);
        for code in ErrorCode::ALL {
            let n = covered.iter().filter(|c| *c == code).count();
            let expected = usize::from(*code != ErrorCode::StaleWrite);
            assert_eq!(n, expected, "{}", code.as_str());
        }
    }

    #[test]
    fn display_never_contains_internal_detail() {
        let err = AppError::internal("password=rahasia");
        assert_eq!(err.to_string(), "internal_error");
        assert_eq!(err.public_details(), json!({}));
    }

    #[test]
    fn constructors_and_details() {
        assert_eq!(AppError::not_found("exam").code(), ErrorCode::NotFound);
        assert_eq!(
            AppError::not_found("exam").public_details(),
            json!({ "entity": "exam" })
        );

        let fields = vec![FieldError {
            field: "username".to_owned(),
            code: "required".to_owned(),
        }];
        let err = AppError::validation(fields);
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
        assert_eq!(
            err.public_details(),
            json!({ "fields": [{ "field": "username", "code": "required" }] })
        );

        let err = AppError::Validation {
            code: ValidationCode::MissingAnswerKey,
            fields: vec![],
            details: json!({ "numbers": [3, 7] }),
        };
        assert_eq!(
            err.public_details(),
            json!({ "numbers": [3, 7], "fields": [] })
        );

        let err = AppError::Conflict {
            code: ConflictCode::ConstraintViolation,
            details: json!({ "constraint": "role_hierarchy_cycle" }),
        };
        assert_eq!(err.code(), ErrorCode::ConstraintViolation);
        assert_eq!(
            err.public_details(),
            json!({ "constraint": "role_hierarchy_cycle" })
        );

        let err = AppError::Forbidden {
            reason: DenyReason::AccountLocked,
            details: Value::Null,
        };
        assert_eq!(err.public_details(), json!({}));
        assert_eq!(AppError::Gone.code(), ErrorCode::TenantTerminated);
    }
}
