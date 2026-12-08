//! Penerbitan event realtime ke kanal Dragonfly (BE §11, ADR-0007). Implementasi di
//! `infrastructure`.

use std::future::Future;

use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use serde_json::{Value, json};

/// Penerima `authz_changed` (BE §9.8): staf (frontend memuat ulang menu) dan kanal internal antar
/// node (cache izin dibuang).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthzAudience {
    Staff,
    Internal,
}

/// Event katalog PRD 7.3 yang sudah dipakai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Sesi `session` milik `user` dicabut (PRD AUTH-09).
    ForceLogout { user: UserId, session: SessionId },
    /// Data otorisasi tenant berubah dan `authz_epoch` naik (BE §9.8, Q-068). Data kosong.
    AuthzChanged(AuthzAudience),
}

impl Event {
    /// Nama event (`type` di amplop BE §11.4).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ForceLogout { .. } => "force_logout",
            Self::AuthzChanged(_) => "authz_changed",
        }
    }

    /// Topik tanpa awalan tenant: kanal = `t:{tid}:{topic}` (BE §11.3).
    pub fn topic(&self) -> String {
        match self {
            Self::ForceLogout { user, .. } => format!("user:{user}"),
            Self::AuthzChanged(AuthzAudience::Staff) => "staff".to_owned(),
            Self::AuthzChanged(AuthzAudience::Internal) => "internal".to_owned(),
        }
    }

    /// `data` di amplop.
    pub fn data(&self) -> Value {
        match self {
            Self::ForceLogout { session, .. } => json!({ "session_id": session.to_string() }),
            Self::AuthzChanged(_) => json!({}),
        }
    }
}

/// Upaya terbaik: kegagalan dicatat adapter. Klien yang tertinggal mengambil snapshot (FE §10.3).
pub trait EventPublisher: Send + Sync {
    fn publish(&self, tenant: TenantId, event: &Event) -> impl Future<Output = ()> + Send;
}

/// Mem-publish `authz_changed` ke kanal staf dan internal; dipanggil setelah commit perubahan
/// yang menaikkan `authz_epoch`.
pub async fn publish_authz_changed<P: EventPublisher>(publisher: &P, tenant: TenantId) {
    for audience in [AuthzAudience::Staff, AuthzAudience::Internal] {
        publisher
            .publish(tenant, &Event::AuthzChanged(audience))
            .await;
    }
}
