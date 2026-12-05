//! Penerbitan event realtime ke kanal Dragonfly (BE §11, ADR-0007). Implementasi di
//! `infrastructure`.

use std::future::Future;

use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use serde_json::{Value, json};

/// Event katalog PRD 7.3 yang sudah dipakai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Sesi `session` milik `user` dicabut (PRD AUTH-09).
    ForceLogout { user: UserId, session: SessionId },
}

impl Event {
    /// Nama event (`type` di amplop BE §11.4).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ForceLogout { .. } => "force_logout",
        }
    }

    /// Topik tanpa awalan tenant: kanal = `t:{tid}:{topic}` (BE §11.3).
    pub fn topic(&self) -> String {
        match self {
            Self::ForceLogout { user, .. } => format!("user:{user}"),
        }
    }

    /// `data` di amplop.
    pub fn data(&self) -> Value {
        match self {
            Self::ForceLogout { session, .. } => json!({ "session_id": session.to_string() }),
        }
    }
}

/// Upaya terbaik: kegagalan dicatat adapter. Klien yang tertinggal mengambil snapshot (FE §10.3).
pub trait EventPublisher: Send + Sync {
    fn publish(&self, tenant: TenantId, event: &Event) -> impl Future<Output = ()> + Send;
}
