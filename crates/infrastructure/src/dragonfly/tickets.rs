//! Tiket WebSocket `t:{tid}:wsticket:{ticket}` = `{uid, sid}` (BE §11.1, Q-087).

use std::fmt::Write as _;

use application::ports::identity::PortError;
use application::ports::realtime::{TicketHolder, WS_TICKET_TTL, WsTickets};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::KeysInterface;
use fred::types::Expiration;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::seconds;

#[derive(Clone)]
pub struct DragonflyWsTickets {
    client: Client,
}

impl DragonflyWsTickets {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    fn key(tenant: TenantId, ticket: &str) -> String {
        format!("t:{tenant}:wsticket:{ticket}")
    }
}

#[derive(Serialize, Deserialize)]
struct Holder {
    uid: String,
    sid: String,
}

/// 256 bit acak dalam hex huruf kecil (64 karakter).
fn new_ticket() -> String {
    let bytes: [u8; 32] = rand::random();
    bytes
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

impl WsTickets for DragonflyWsTickets {
    async fn issue(&self, tenant: TenantId, holder: TicketHolder) -> Result<String, PortError> {
        let ticket = new_ticket();
        let value = serde_json::to_string(&Holder {
            uid: holder.user.to_string(),
            sid: holder.session.to_string(),
        })
        .map_err(PortError::new)?;
        self.client
            .set::<(), _, _>(
                Self::key(tenant, &ticket),
                value,
                Some(Expiration::EX(seconds(WS_TICKET_TTL))),
                None,
                false,
            )
            .await
            .map_err(PortError::new)?;
        Ok(ticket)
    }

    async fn take(
        &self,
        tenant: TenantId,
        ticket: &str,
    ) -> Result<Option<TicketHolder>, PortError> {
        let value: Option<String> = self
            .client
            .getdel(Self::key(tenant, ticket))
            .await
            .map_err(PortError::new)?;
        let Some(value) = value else {
            return Ok(None);
        };
        let holder: Holder = serde_json::from_str(&value).map_err(PortError::new)?;
        let user = Uuid::parse_str(&holder.uid).map_err(PortError::new)?;
        let session = Uuid::parse_str(&holder.sid).map_err(PortError::new)?;
        Ok(Some(TicketHolder {
            user: UserId::from_uuid(user),
            session: SessionId::from_uuid(session),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiket_64_hex_huruf_kecil_dan_berbeda() {
        let (a, b) = (new_ticket(), new_ticket());
        assert_eq!(a.len(), 64);
        assert!(
            a.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        );
        assert_ne!(a, b);
    }
}
