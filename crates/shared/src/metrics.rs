//! Nama metrik minimum BE §16. Hanya konstanta: pencatatan memakai crate `metrics` di lapisan
//! yang memilikinya, dan deskripsinya didaftarkan saat observability diinisialisasi.

/// Histogram; label `route`, `status`, `tenant`.
pub const HTTP_REQUEST_DURATION_SECONDS: &str = "http_request_duration_seconds";
/// Histogram; label `tenant`.
pub const ANSWER_SAVE_DURATION_SECONDS: &str = "answer_save_duration_seconds";
/// Counter; label `tenant`.
pub const ANSWER_STALE_WRITES_TOTAL: &str = "answer_stale_writes_total";
/// Gauge; label `tenant`, `kind` (`student`/`staff`).
pub const WS_CONNECTIONS: &str = "ws_connections";
/// Histogram; label `type`.
pub const WS_EVENT_LATENCY_SECONDS: &str = "ws_event_latency_seconds";
/// Counter; label `tenant`.
pub const WS_QUEUE_OVERFLOW_TOTAL: &str = "ws_queue_overflow_total";
/// Counter; label `decision`, `policy_id`.
pub const AUTHZ_DECISIONS_TOTAL: &str = "authz_decisions_total";
/// Counter; label `policy_id`, `tenant`.
pub const AUTHZ_DIVERGENCES_TOTAL: &str = "authz_divergences_total";
/// Histogram; tanpa label.
pub const AUTHZ_EVAL_DURATION_SECONDS: &str = "authz_eval_duration_seconds";
/// Gauge; label `kind`.
pub const JOBS_LAG_SECONDS: &str = "jobs_lag_seconds";
/// Gauge; label `role`.
pub const DB_POOL_IN_USE: &str = "db_pool_in_use";
