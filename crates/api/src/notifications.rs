//! F2-07.1: lonceng notifikasi staf (PRD NTF-02, NTF-05, 9; Q-173 opsi a, ADR-0032). Rute
//! `.authenticated()`: use case mensyaratkan minimal satu peran staf aktif, seperti kanal `staff`.

use std::sync::Arc;

use application::notifications::{ListNotificationsInput, NotificationPage, ReadNotifications};
use application::ports::authz::{Authorizer, SessionRoleStore};
use application::ports::notifications::{Notification, NotificationInbox};
use axum::Json;
use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use domain::notification::Notice;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::access::{PageQuery, parse_limit, timestamp};
use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::query::QueryParams;
use crate::routing::{RouteTable, get, post};

/// Dependensi rute notifikasi.
pub struct NotificationState<N, Z, A> {
    notifications: Arc<ReadNotifications<N, Z, A>>,
    authenticator: Authenticator,
}

impl<N, Z, A> Clone for NotificationState<N, Z, A> {
    fn clone(&self) -> Self {
        Self {
            notifications: Arc::clone(&self.notifications),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<N, Z, A> NotificationState<N, Z, A> {
    pub fn new(notifications: ReadNotifications<N, Z, A>, authenticator: Authenticator) -> Self {
        Self {
            notifications: Arc::new(notifications),
            authenticator,
        }
    }
}

impl<N, Z, A> FromRef<NotificationState<N, Z, A>> for Authenticator {
    fn from_ref(state: &NotificationState<N, Z, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/notifications`.
pub fn routes<N, Z, A>(state: NotificationState<N, Z, A>) -> RouteTable
where
    N: NotificationInbox + 'static,
    Z: SessionRoleStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            get("/api/v1/admin/notifications")
                .authenticated()
                .handler(list_notifications::<N, Z, A>),
        )
        .register(
            post("/api/v1/admin/notifications/read")
                .authenticated()
                .handler(mark_notifications_read::<N, Z, A>),
        )
        .with_state(state)
}

/// Jenis dan isi notifikasi.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum NotificationContent {
    /// Pelanggaran siswa.
    Violation {
        /// `fullscreen_exit`, `tab_hidden`, atau `window_blur`.
        r#type: &'static str,
        strikes: i64,
        strike_limit: i64,
        /// Pelanggaran ini memblokir peserta.
        blocked: bool,
    },
    /// Kejadian perangkat siswa.
    DeviceEvent {
        /// `account_in_use`, `approval_requested`, `reset_requested`, atau `switched`.
        kind: &'static str,
        device_label: Option<String>,
        previous_device_label: Option<String>,
    },
    /// *Tindakan Sistem*.
    SystemNotice {
        /// `auto_submit`.
        kind: &'static str,
        /// Peserta yang dikumpulkan otomatis.
        count: u32,
    },
}

impl From<Notice> for NotificationContent {
    fn from(notice: Notice) -> Self {
        match notice {
            Notice::Violation {
                kind,
                strikes,
                strike_limit,
                blocked,
            } => Self::Violation {
                r#type: kind.as_str(),
                strikes,
                strike_limit,
                blocked,
            },
            Notice::Device {
                kind,
                device_label,
                previous_device_label,
            } => Self::DeviceEvent {
                kind: kind.as_str(),
                device_label,
                previous_device_label,
            },
            Notice::AutoSubmitted { count } => Self::SystemNotice {
                kind: "auto_submit",
                count,
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NotificationResponse {
    pub id: String,
    /// RFC 3339, UTC.
    pub created_at: String,
    pub read: bool,
    pub exam_id: Option<String>,
    pub exam_title: Option<String>,
    pub student_id: Option<String>,
    pub student_name: Option<String>,
    pub class_name: Option<String>,
    pub participant_id: Option<String>,
    #[serde(flatten)]
    pub content: NotificationContent,
}

impl From<Notification> for NotificationResponse {
    fn from(item: Notification) -> Self {
        Self {
            id: item.id.to_string(),
            created_at: timestamp(item.created_at),
            read: item.read,
            exam_id: item.exam.map(|id| id.to_string()),
            exam_title: item.exam_title,
            student_id: item.student.map(|id| id.to_string()),
            student_name: item.student_name,
            class_name: item.class_name,
            participant_id: item.participant.map(|id| id.to_string()),
            content: item.notice.into(),
        }
    }
}

/// Isi lonceng, terbaru lebih dulu.
#[derive(Debug, Serialize, ToSchema)]
pub struct NotificationListResponse {
    pub items: Vec<NotificationResponse>,
    /// Belum dibaca, berhenti di 100.
    pub unread: u32,
    pub next_cursor: Option<String>,
}

impl From<NotificationPage> for NotificationListResponse {
    fn from(NotificationPage { page, unread }: NotificationPage) -> Self {
        Self {
            items: page.items.into_iter().map(Into::into).collect(),
            unread,
            next_cursor: page.next_cursor,
        }
    }
}

/// Body `POST /admin/notifications/read`. Field yang tidak dikirim dianggap kosong.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct MarkReadRequest {
    /// ID notifikasi terbaru yang sudah tampil; semua sampai notifikasi itu menjadi dibaca.
    pub up_to: String,
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/notifications",
    tag = "notifications",
    security(("bearer" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "Notifikasi 30 hari terakhir sejak akun pemanggil dibuat, tentang siswa yang diawasinya.", body = NotificationListResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa peran staf aktif, `validation_failed`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn list_notifications<N: NotificationInbox, Z: SessionRoleStore, A: Authorizer>(
    State(state): State<NotificationState<N, Z, A>>,
    principal: Principal,
    Client(client): Client,
    QueryParams(query): QueryParams<PageQuery>,
) -> Result<Json<NotificationListResponse>, ApiError> {
    let who = principal.actor(client.ip);
    let input = ListNotificationsInput {
        limit: parse_limit(query.limit.as_deref())?,
        cursor: query.cursor,
    };
    let page = state.notifications.list(&who, input).await?;
    Ok(Json(page.into()))
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/notifications/read",
    tag = "notifications",
    security(("bearer" = [])),
    request_body = MarkReadRequest,
    responses(
        (status = 204, description = "Ditandai. Penanda tidak pernah mundur; saat impersonasi tidak ada yang berubah."),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa peran staf aktif, `not_found`, `validation_failed`.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn mark_notifications_read<N: NotificationInbox, Z: SessionRoleStore, A: Authorizer>(
    State(state): State<NotificationState<N, Z, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<MarkReadRequest>,
) -> Result<StatusCode, ApiError> {
    let who = principal.actor(client.ip);
    state.notifications.mark_read(&who, &body.up_to).await?;
    Ok(StatusCode::NO_CONTENT)
}
