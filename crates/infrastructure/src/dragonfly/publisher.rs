//! Penerbit event realtime (BE §11.4, ADR-0007 keputusan 3).

use application::ports::realtime::{Event, EventPublisher, tenant_channel, timestamp};
use domain::tenant::TenantId;
use fred::clients::Client;
use fred::interfaces::{ClientLike, PubsubInterface};
use serde_json::Value;
use time::OffsetDateTime;

use super::script::LuaScript;
use super::{DragonflyError, fail_fast};

/// KEYS[1] = `t:{tid}:seq:{topic}`. ARGV = kanal, amplop sebelum nilai `seq`, sesudahnya.
/// `INCR` dan `PUBLISH` dalam satu skrip agar urutan `seq` sama dengan urutan `PUBLISH`.
const PUBLISH: &str = r"
local seq = redis.call('INCR', KEYS[1])
redis.call('PUBLISH', ARGV[1], ARGV[2] .. seq .. ARGV[3])
return seq
";

static PUBLISH_SCRIPT: LuaScript = LuaScript::new(PUBLISH);

#[derive(Clone)]
pub struct DragonflyPublisher {
    client: Client,
}

impl DragonflyPublisher {
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

/// Amplop BE §11.4 dibelah di posisi nilai `seq`, yang diisi skrip, atau null (ADR-0026).
fn envelope(tenant: TenantId, topic: &str, event: &Event, at: OffsetDateTime) -> (String, String) {
    let string = |s: String| Value::String(s).to_string();
    let head = format!(
        r#"{{"type":{},"tenant_id":{},"topic":{},"seq":"#,
        string(event.kind().to_owned()),
        string(tenant.to_string()),
        string(topic.to_owned()),
    );
    let tail = format!(
        r#","at":{},"data":{}}}"#,
        string(timestamp(at)),
        event.data()
    );
    (head, tail)
}

impl EventPublisher for DragonflyPublisher {
    async fn publish(&self, tenant: TenantId, event: &Event) {
        let topic = event.topic();
        let (head, tail) = envelope(tenant, &topic, event, OffsetDateTime::now_utc());
        let channel = tenant_channel(tenant, &topic);
        let result: Result<i64, DragonflyError> = if event.sequenced() {
            PUBLISH_SCRIPT
                .call(
                    &self.client,
                    vec![format!("t:{tenant}:seq:{topic}")],
                    vec![channel, head, tail],
                )
                .await
        } else {
            self.client
                .with_options(&fail_fast())
                .publish(channel, format!("{head}null{tail}"))
                .await
        };
        if let Err(error) = result {
            tracing::warn!(%error, kind = event.kind(), "event realtime gagal diterbitkan");
        }
    }
}

#[cfg(test)]
mod tests {
    use domain::identity::{SessionId, UserId};
    use uuid::Uuid;

    use super::*;

    #[test]
    fn amplop_lengkap_setelah_seq_diisi() {
        let tenant = TenantId::from_uuid(Uuid::from_u128(0xa));
        let event = Event::ForceLogout {
            user: UserId::from_uuid(Uuid::from_u128(0x11)),
            session: SessionId::from_uuid(Uuid::from_u128(0x51)),
        };
        let at =
            OffsetDateTime::from_unix_timestamp_nanos(1_796_113_302_120_456_789).expect("waktu");
        let (head, tail) = envelope(tenant, &event.topic(), &event, at);
        let parsed: Value = serde_json::from_str(&format!("{head}1842{tail}")).expect("json");
        assert_eq!(
            parsed,
            serde_json::json!({
                "type": "force_logout",
                "tenant_id": tenant.to_string(),
                "topic": event.topic(),
                "seq": 1842,
                "at": timestamp(at),
                "data": event.data(),
            })
        );
        assert_eq!(timestamp(at).len(), "2026-12-01T08:15:02.120Z".len());
        assert!(timestamp(at).ends_with(".120Z"));
    }
}
