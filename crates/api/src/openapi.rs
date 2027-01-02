//! Dokumen OpenAPI dari anotasi utoipa (BE §2.3 `cargo xtask gen-openapi`, FE §7.1). Ditulis ke
//! `openapi.json` di akar repositori lewat `ezcbt-api openapi`; frontend membangkitkan tipenya dari
//! berkas itu.

use shared::error::ErrorCode;
use utoipa::openapi::schema::{AdditionalProperties, ObjectBuilder, SchemaType, Type};
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::openapi::{RefOr, Schema};
use utoipa::{Modify, OpenApi, PartialSchema, ToSchema};

/// Amplop galat `{"code", "message", "details"}` (BE §7.1). Hanya untuk dokumentasi; respons
/// sebenarnya dibentuk [`crate::error::ApiError`].
pub struct ErrorEnvelope;

impl PartialSchema for ErrorEnvelope {
    fn schema() -> RefOr<Schema> {
        let codes: Vec<&str> = ErrorCode::ALL.iter().map(|code| code.as_str()).collect();
        ObjectBuilder::new()
            .property(
                "code",
                ObjectBuilder::new()
                    .schema_type(SchemaType::new(Type::String))
                    .enum_values(Some(codes))
                    .description(Some("Kode galat BE §7.2.")),
            )
            .required("code")
            .property(
                "message",
                ObjectBuilder::new()
                    .schema_type(SchemaType::new(Type::String))
                    .description(Some("Pesan sesuai `Accept-Language` (`id` | `en`).")),
            )
            .required("message")
            .property(
                "details",
                ObjectBuilder::new()
                    .schema_type(SchemaType::new(Type::Object))
                    .additional_properties(Some(AdditionalProperties::<Schema>::FreeForm(true)))
                    .description(Some("Rincian per kode (BE §7.2); `{}` bila tidak ada.")),
            )
            .required("details")
            .into()
    }
}

impl ToSchema for ErrorEnvelope {}

struct BearerAuth;

impl Modify for BearerAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(
                HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
            ),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Ezyverse CBT API",
        description = "REST /api/v1 (PRD 9, ARCHITECTURE-BACKEND.md). Dihasilkan oleh `cargo xtask gen-openapi`; jangan diedit."
    ),
    paths(
        crate::bootstrap::bootstrap,
        crate::auth::routes::login,
        crate::auth::routes::refresh,
        crate::auth::routes::logout,
        crate::auth::session::get_roles,
        crate::auth::session::put_roles,
        crate::auth::session::me,
        crate::access::permission,
        crate::access::user,
        crate::access::simulate,
        crate::access::divergences,
        crate::access_manage::permissions,
        crate::access_manage::roles,
        crate::access_manage::set_role_permissions,
        crate::access_manage::assignments,
        crate::access_manage::assign,
        crate::access_manage::revoke,
        crate::access_manage::constraints,
        crate::access_manage::policies,
        crate::access_manage::set_policy_mode,
        crate::master::list_years,
        crate::master::create_year,
        crate::master::update_year,
        crate::master::delete_year,
        crate::master::classes::list_classes,
        crate::master::classes::create_class,
        crate::master::classes::update_class,
        crate::master::classes::delete_class,
        crate::master::coded::list_subjects,
        crate::master::coded::create_subject,
        crate::master::coded::update_subject,
        crate::master::coded::delete_subject,
        crate::master::coded::list_exam_types,
        crate::master::coded::create_exam_type,
        crate::master::coded::update_exam_type,
        crate::master::coded::delete_exam_type,
        crate::master::slots::list_session_slots,
        crate::master::slots::create_session_slot,
        crate::master::slots::update_session_slot,
        crate::master::slots::delete_session_slot,
        crate::master::slots::list_rooms,
        crate::master::slots::create_room,
        crate::master::slots::update_room,
        crate::master::slots::delete_room,
        crate::master::students::list_students,
        crate::master::students::create_student,
        crate::master::students::update_student,
        crate::master::students::delete_student,
        crate::settings::get_settings,
        crate::settings::update_settings,
        crate::settings::preview_auto_submit,
        crate::school_profile::get_school_profile,
        crate::school_profile::update_school_profile,
        crate::school_profile::put_school_logo,
        crate::school_profile::delete_school_logo,
        crate::school_profile::put_principal_signature,
        crate::school_profile::delete_principal_signature,
        crate::staff::list_staff,
        crate::staff::create_staff,
        crate::staff::update_staff,
        crate::staff::delete_staff,
        crate::accounts::unlock_accounts,
        crate::student_credentials::reset_student_credentials,
        crate::student_credentials::reveal_student_credentials,
        crate::staff_import::import_staff,
        crate::student_import::import_students,
        crate::photo_import::import_photos,
        crate::jobs::get_job,
        crate::notifications::list_notifications,
        crate::notifications::mark_notifications_read,
        crate::media::upload_media,
        crate::media::download_media,
        crate::question_bank::list_packages,
        crate::question_bank::create_package,
        crate::question_bank::get_package,
        crate::question_bank::update_package,
        crate::question_bank::delete_package,
        crate::question_bank::set_package_shares,
        crate::question_bank::list_share_recipients,
        crate::question_bank::copy_package,
        crate::question_bank::list_questions,
        crate::question_bank::create_question,
        crate::question_bank::get_question,
        crate::question_bank::update_question,
        crate::question_bank::delete_question,
        crate::question_import::import_questions,
        crate::passages::list_passages,
        crate::passages::create_passage,
        crate::passages::get_passage,
        crate::passages::update_passage,
        crate::passages::delete_passage,
        crate::exams::list_exams,
        crate::exams::create_exam,
        crate::exams::get_exam,
        crate::exams::update_exam,
        crate::exams::delete_exam,
        crate::devices::list_device_requests,
        crate::devices::decide_device_requests,
        crate::devices::end_student_session,
        crate::monitoring::list_participants,
        crate::violation_report::list_violations,
        crate::violation_report::list_focus_indicators,
        crate::violation_report::export_violations,
        crate::answer_review::participant_answers,
        crate::proctoring::warn_participant,
        crate::proctoring::extend_time,
        crate::proctoring::unblock_participant,
        crate::proctoring::reopen_participant,
        crate::proctoring::force_submit_participant,
        crate::proctoring::kick_participant,
        crate::proctoring::unblock_participants,
        crate::proctoring::force_submit_participants,
        crate::student::list_student_exams,
        crate::student::start_exam,
        crate::student::exam_paper,
        crate::student::exam_state,
        crate::student::save_answer,
        crate::student::sync_answers,
        crate::student::submit_exam,
        crate::student::report_violation,
        crate::student::report_indicator,
        crate::student::acknowledge_warning,
        crate::ws::routes::issue_ticket,
        crate::platform::list_plans,
        crate::platform::list_tenants,
        crate::platform::create_tenant,
        crate::platform::update_tenant,
        crate::platform::impersonate,
    ),
    components(schemas(ErrorEnvelope)),
    modifiers(&BearerAuth)
)]
struct ApiDoc;

/// `openapi.json` yang di-commit, dengan baris baru di akhir.
pub fn json() -> Result<String, serde_json::Error> {
    let mut doc = ApiDoc::openapi();
    // Versi build tidak ikut dokumen agar berkas hanya berubah saat kontrak berubah.
    doc.info.version = "v1".to_owned();
    // `license` diisi utoipa dari Cargo.toml yang tidak punya lisensi; nama kosong tidak sah di OpenAPI.
    doc.info.license = None;
    let mut text = doc.to_pretty_json()?;
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dokumen_memuat_rute_dan_semua_kode_galat() {
        let text = json().expect("json");
        let doc: serde_json::Value = serde_json::from_str(&text).expect("valid");
        for path in [
            "/api/v1/bootstrap",
            "/api/v1/auth/login",
            "/api/v1/auth/refresh",
            "/api/v1/auth/logout",
            "/api/v1/auth/session/roles",
            "/api/v1/auth/me",
            "/api/v1/admin/access/review/permissions/{key}",
            "/api/v1/admin/access/review/users/{id}",
            "/api/v1/admin/access/simulate",
            "/api/v1/admin/access/divergences",
            "/api/v1/ws/ticket",
            "/api/v1/admin/academic-years",
            "/api/v1/admin/academic-years/{id}",
            "/api/v1/admin/classes",
            "/api/v1/admin/classes/{id}",
            "/api/v1/admin/subjects",
            "/api/v1/admin/subjects/{id}",
            "/api/v1/admin/exam-types",
            "/api/v1/admin/exam-types/{id}",
            "/api/v1/admin/session-slots",
            "/api/v1/admin/session-slots/{id}",
            "/api/v1/admin/rooms",
            "/api/v1/admin/rooms/{id}",
            "/api/v1/admin/students",
            "/api/v1/admin/students/{id}",
            "/api/v1/admin/students/import",
            "/api/v1/admin/students/photos",
            "/api/v1/jobs/{id}",
            "/api/v1/admin/notifications",
            "/api/v1/admin/notifications/read",
            "/api/v1/admin/media",
            "/api/v1/media/{media_id}",
            "/api/v1/admin/question-packages",
            "/api/v1/admin/question-packages/{id}",
            "/api/v1/admin/question-packages/{id}/shares",
            "/api/v1/admin/question-packages/{id}/share-recipients",
            "/api/v1/admin/question-packages/{id}/copy",
            "/api/v1/admin/question-packages/{id}/questions",
            "/api/v1/admin/question-packages/{id}/questions/{question_id}",
            "/api/v1/admin/passages",
            "/api/v1/admin/passages/{id}",
            "/api/v1/admin/exams",
            "/api/v1/admin/exams/{id}",
            "/api/v1/admin/exams/{id}/device-requests",
            "/api/v1/admin/exams/{id}/device-requests/decide",
            "/api/v1/admin/students/{id}/end-session",
            "/api/v1/admin/exams/{id}/participants",
            "/api/v1/admin/exams/{id}/violations",
            "/api/v1/admin/exams/{id}/violations/export",
            "/api/v1/admin/exams/{id}/focus-indicators",
            "/api/v1/admin/settings",
            "/api/v1/admin/settings/auto-submit-preview",
            "/api/v1/admin/settings/school-profile",
            "/api/v1/admin/settings/school-profile/logo",
            "/api/v1/admin/settings/school-profile/signature",
            "/api/v1/student/exams",
            "/api/v1/student/exams/{id}/start",
            "/api/v1/student/exams/{id}/paper",
            "/api/v1/student/exams/{id}/state",
        ] {
            assert!(doc["paths"][path].is_object(), "{path}");
        }
        let codes = &doc["components"]["schemas"]["ErrorEnvelope"]["properties"]["code"]["enum"];
        assert_eq!(
            codes.as_array().map(Vec::len),
            Some(ErrorCode::ALL.len()),
            "semua kode BE §7.2"
        );
    }

    #[test]
    fn dokumen_deterministik() {
        assert_eq!(json().expect("1"), json().expect("2"));
    }
}
