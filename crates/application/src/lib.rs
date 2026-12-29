//! Use case (command/query), port (trait), DTO internal (BE §2.1, §6.2).

pub mod access;
pub mod authz;
pub mod devices;
pub mod exam_channels;
pub mod exams;
pub mod identity;
pub mod job_runs;
pub mod master;
pub mod media;
pub mod media_url;
pub mod participants;
pub mod photo_import;
pub mod platform;
pub mod ports;
pub mod question_bank;
pub mod rbac;
pub mod realtime;
pub mod review;
pub mod session_roles;
pub(crate) mod sheet_import;
pub mod staff;
pub mod staff_import;
pub mod student_exams;
pub mod student_import;
pub mod tenancy;
pub mod upload_job;
