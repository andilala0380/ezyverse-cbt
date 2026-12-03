//! Adapter PostgreSQL (BE §6.3). Query eksplisit dengan `sqlx::query!`/`query_as!`, mode offline
//! (`.sqlx/`). Tipe pool tidak diekspos ke `api` atau `application` (BE §5.4).

pub mod platform;
