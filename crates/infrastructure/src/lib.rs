//! Adapter: postgres, dragonfly, s3, cedar, ai, email (BE §2.1, §6.3).

pub mod archive;
pub mod cedar;
pub mod crypto;
pub mod dragonfly;
pub mod login_limiter;
pub mod observability;
pub mod password;
pub mod postgres;
pub mod s3;
pub mod spreadsheet;
