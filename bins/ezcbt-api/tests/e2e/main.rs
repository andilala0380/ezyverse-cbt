//! Uji ujung ke ujung `ezcbt-api`: satu binary uji dengan lingkungan bersama (`support`).

mod academic_years;
mod access_manage;
mod access_review;
mod account_unlock;
mod answer_review;
mod auth;
// Suite otorisasi registri rute (BE §18): sumbernya di `tests/authz/`.
#[path = "../../../../tests/authz/routes.rs"]
mod authz;
mod bootstrap;
mod bulk_actions;
mod classes;
mod coded_master;
mod device_decisions;
mod device_requests;
mod exam_channels;
mod exams;
mod extend_time;
mod force_submit_kick;
mod media;
mod media_download;
mod monitoring;
mod notifications;
mod passages;
mod photo_import;
mod platform;
mod proctor_scope;
mod progress;
mod question_import;
mod question_packages;
mod questions;
mod realtime;
mod reopen;
mod session_registry;
mod session_roles;
mod session_slots_rooms;
mod settings;
mod staff_import;
mod student_exams;
mod student_import;
mod students;
mod support;
mod system_users;
mod violation_report;
mod warnings;
mod ws_client;
