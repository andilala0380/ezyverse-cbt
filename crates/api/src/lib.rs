//! Axum: router, extractor, handler, DTO HTTP, gateway WS (BE §2.1, §6.4).

pub mod access;
pub mod access_manage;
pub mod auth;
pub mod bootstrap;
pub mod error;
pub mod exams;
pub mod jobs;
pub mod json;
pub mod master;
pub mod media;
pub mod observability;
pub mod openapi;
pub mod passages;
pub mod photo_import;
pub mod platform;
pub mod query;
pub mod question_bank;
pub mod question_import;
pub mod router;
pub mod routing;
pub mod staff;
mod stream;
pub mod student;
pub mod student_import;
pub mod tenancy;
pub mod upload;
pub mod ws;
