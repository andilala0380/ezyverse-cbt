//! Frame klien dan balasan server (Q-044, Q-088, Q-090, Q-159).

use std::collections::BTreeMap;

use application::exam_channels::WatchedStudents;
use application::ports::realtime::timestamp;
use axum::extract::ws::Utf8Bytes;
use domain::exam::ExamId;
use domain::identity::UserId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use serde::Deserialize;
use serde_json::{Value, json};
use shared::error::ErrorCode;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

/// Frame klien terbesar; yang lebih besar menutup koneksi dengan kode 1009 (Q-088).
pub(crate) const FRAME_LIMIT: usize = 4 * 1024;

/// Frame klien: amplop event dengan `type` dan, untuk langganan, `topic` (Q-044).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Inbound {
    Ping,
    Subscribe(String),
    Unsubscribe(String),
    /// Diterima tanpa efek sampai event yang memakainya ada (Q-088).
    Ack,
    /// Bukan JSON, `type` tak dikenal, atau `topic` tidak ada.
    Invalid {
        topic: Option<String>,
    },
}

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    topic: Option<String>,
}

pub(crate) fn parse(text: &str) -> Inbound {
    let Ok(raw) = serde_json::from_str::<Raw>(text) else {
        return Inbound::Invalid { topic: None };
    };
    match (raw.kind.as_str(), raw.topic) {
        ("ping", _) => Inbound::Ping,
        ("ack", _) => Inbound::Ack,
        ("subscribe", Some(topic)) => Inbound::Subscribe(topic),
        ("unsubscribe", Some(topic)) => Inbound::Unsubscribe(topic),
        (_, topic) => Inbound::Invalid { topic },
    }
}

/// Topik dari frame klien, relatif terhadap tenant koneksi (BE §11.3).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Topic {
    /// `exam:{eid}:staff`, satu-satunya topik yang dapat dilanggani lewat frame.
    ExamStaff(ExamId),
    /// Topik katalog lain: kanal otomatis (`user:{uid}`, `staff`, `platform:broadcast`,
    /// `exam:{eid}:students`) atau kanal internal.
    Known,
    /// Menyebut kanal Dragonfly langsung (`t:{tid}:…`), termasuk kanal tenant lain.
    Foreign,
    Unknown,
}

pub(crate) fn classify(topic: &str) -> Topic {
    if topic.starts_with("t:") {
        return Topic::Foreign;
    }
    let id = |raw: &str| Uuid::parse_str(raw).is_ok();
    let parts: Vec<&str> = topic.split(':').collect();
    if let ["exam", exam, "staff"] = parts.as_slice() {
        // Hanya bentuk baku, agar `topic` balasan sama dengan `topic` event-nya.
        return Uuid::parse_str(exam)
            .map(ExamId::from_uuid)
            .ok()
            .filter(|id| id.to_string() == *exam)
            .map_or(Topic::Unknown, Topic::ExamStaff);
    }
    let known = match parts.as_slice() {
        ["staff"] | ["internal"] | ["platform", "broadcast"] => true,
        ["user", user] => id(user),
        ["exam", exam, "students"] => id(exam),
        _ => false,
    };
    if known { Topic::Known } else { Topic::Unknown }
}

/// Balasan untuk langganan yang ditolak atau frame yang tidak sah (Q-088), tanpa `tenant_id`/`seq`.
pub(crate) fn error(topic: Option<&str>, code: ErrorCode, at: OffsetDateTime) -> String {
    json!({
        "type": "error",
        "topic": topic,
        "at": timestamp(at),
        "data": { "code": code.as_str() },
    })
    .to_string()
}

/// Langganan `topic` sudah aktif di node ini (Q-159, ADR-0023); klien mengambil snapshot sesudahnya.
pub(crate) fn subscribed(topic: &str, at: OffsetDateTime) -> String {
    json!({
        "type": "subscribed",
        "topic": topic,
        "at": timestamp(at),
        "data": {},
    })
    .to_string()
}

/// Petunjuk menyambung ulang ke node lain saat node berhenti (Q-090).
pub(crate) fn reconnect_hint(tenant: TenantId, at: OffsetDateTime) -> String {
    json!({
        "type": "reconnect_hint",
        "tenant_id": tenant.to_string(),
        "topic": null,
        "seq": null,
        "at": timestamp(at),
        "data": {},
    })
    .to_string()
}

/// Event di kanal staf yang hanya diteruskan menurut cakupan penerimanya (ADR-0036).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StaffEvent {
    /// Ujian yang cakupannya diperiksa; `None` bila siswanya tidak punya ujian hari itu.
    exam: Option<ExamId>,
    envelope: Value,
    text: Utf8Bytes,
}

/// Siswa yang disebut `value.student_id`.
fn student(value: &Value) -> Option<StudentId> {
    let id = value.get("student_id")?.as_str()?;
    Uuid::parse_str(id).ok().map(StudentId::from_uuid)
}

impl StaffEvent {
    /// `None` bila pesan kanal ini diteruskan apa adanya: kanal selain staf, dan event kanal
    /// `staff` yang tidak menyangkut ujian.
    pub(crate) fn parse(channel: &str, kind: &str, text: &Utf8Bytes) -> Option<Self> {
        let (_, topic) = channel.strip_prefix("t:")?.split_once(':')?;
        let topic_exam = match classify(topic) {
            Topic::ExamStaff(exam) => Some(exam),
            Topic::Known
                if topic == "staff"
                    && matches!(kind, "violation" | "device_event" | "system_notice") =>
            {
                None
            }
            _ => return None,
        };
        let envelope: Value = serde_json::from_str(text.as_str()).ok()?;
        let exam = topic_exam.or_else(|| {
            let id = envelope["data"]["exam_id"].as_str()?;
            Uuid::parse_str(id).ok().map(ExamId::from_uuid)
        });
        Some(Self {
            exam,
            envelope,
            text: text.clone(),
        })
    }

    pub(crate) fn exam(&self) -> Option<ExamId> {
        self.exam
    }

    /// Frame bagi penerima yang mencakup `watched` (`None`: tidak ada siswa ujian itu). Yang tidak
    /// boleh dilihatnya diganti `withheld` dengan `seq` yang sama, agar klien tidak mengira ada
    /// event yang hilang; event tanpa `seq` tidak dikirim.
    pub(crate) fn seen_by(&self, watched: Option<&WatchedStudents>) -> Option<Utf8Bytes> {
        let only = match watched {
            Some(WatchedStudents::All) => return Some(self.text.clone()),
            Some(WatchedStudents::Only(students)) => students,
            None => return self.withheld(),
        };
        let data = &self.envelope["data"];
        if student(data).is_some_and(|id| only.contains(&id)) {
            return Some(self.text.clone());
        }
        let within = |item: &Value| {
            let id = item.as_str().and_then(|id| Uuid::parse_str(id).ok());
            id.map(StudentId::from_uuid)
                .or_else(|| student(item))
                .is_some_and(|id| only.contains(&id))
        };
        for key in ["student_ids", "participants"] {
            let Some(items) = data.get(key).and_then(Value::as_array) else {
                continue;
            };
            let kept: Vec<Value> = items.iter().filter(|item| within(item)).cloned().collect();
            if kept.is_empty() {
                break;
            }
            let mut envelope = self.envelope.clone();
            envelope["data"][key] = Value::Array(kept);
            return Some(envelope.to_string().into());
        }
        self.withheld()
    }

    fn withheld(&self) -> Option<Utf8Bytes> {
        if self.envelope["seq"].is_null() {
            return None;
        }
        let mut envelope = self.envelope.clone();
        envelope["type"] = json!("withheld");
        envelope["data"] = json!({});
        Some(envelope.to_string().into())
    }
}

/// `progress_batch` kanal `t:{tid}:exam:{eid}:staff` (ADR-0026): angka terbaru tiap peserta, tanpa
/// `seq`. `None` bila `channel` bukan kanal itu atau tidak ada peserta.
pub(crate) fn progress_batch(
    channel: &str,
    participants: BTreeMap<Uuid, Value>,
    at: OffsetDateTime,
) -> Option<StaffEvent> {
    let (tenant, topic) = channel.strip_prefix("t:")?.split_once(':')?;
    let Topic::ExamStaff(exam) = classify(topic) else {
        return None;
    };
    if participants.is_empty() {
        return None;
    }
    let batch = json!({
        "type": "progress_batch",
        "tenant_id": tenant,
        "topic": topic,
        "seq": null,
        "at": timestamp(at),
        "data": {
            "exam_id": exam.to_string(),
            "participants": participants.into_values().collect::<Vec<_>>(),
        },
    });
    Some(StaffEvent {
        exam: Some(exam),
        text: batch.to_string().into(),
        envelope: batch,
    })
}

/// Bagian amplop event (BE §11.4) yang dibaca gateway.
#[derive(Debug, Deserialize)]
pub(crate) struct Head {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub data: Value,
}

impl Head {
    pub(crate) fn parse(payload: &str) -> Option<Self> {
        serde_json::from_str(payload).ok()
    }

    /// Umur event sejak `at` dibuat pengirim, untuk `ws_event_latency_seconds`.
    pub(crate) fn age(&self, now: OffsetDateTime) -> Option<f64> {
        let at = OffsetDateTime::parse(self.at.as_deref()?, &Rfc3339).ok()?;
        let age = (now - at).as_seconds_f64();
        (age >= 0.0).then_some(age)
    }

    /// `data.session_id` event `force_logout`.
    pub(crate) fn session_id(&self) -> Option<Uuid> {
        self.uuid("session_id")
    }

    /// Isi event `exam_joined`: pengguna dan ujian yang dimulainya.
    pub(crate) fn exam_joined(&self) -> Option<(UserId, ExamId)> {
        Some((
            UserId::from_uuid(self.uuid("user_id")?),
            ExamId::from_uuid(self.uuid("exam_id")?),
        ))
    }

    /// Peserta di event `participant_progress`, menurut `participant_id`.
    pub(crate) fn progress(mut self) -> Vec<(Uuid, Value)> {
        let Some(Value::Array(participants)) = self.data.get_mut("participants").map(Value::take)
        else {
            return Vec::new();
        };
        participants
            .into_iter()
            .filter_map(|progress| {
                let id = Uuid::parse_str(progress.get("participant_id")?.as_str()?).ok()?;
                Some((id, progress))
            })
            .collect()
    }

    fn uuid(&self, key: &str) -> Option<Uuid> {
        Uuid::parse_str(self.data.get(key)?.as_str()?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0193a000-0000-7000-8000-00000000a001";

    #[test]
    fn frame_klien_dikenali() {
        assert_eq!(parse(r#"{"type":"ping"}"#), Inbound::Ping);
        assert_eq!(parse(r#"{"type":"ack","seq":3}"#), Inbound::Ack);
        assert_eq!(
            parse(r#"{"type":"subscribe","topic":"staff"}"#),
            Inbound::Subscribe("staff".to_owned())
        );
        assert_eq!(
            parse(r#"{"type":"unsubscribe","topic":"x"}"#),
            Inbound::Unsubscribe("x".to_owned())
        );
        assert_eq!(
            parse(r#"{"type":"subscribe"}"#),
            Inbound::Invalid { topic: None }
        );
        assert_eq!(
            parse(r#"{"type":"kick","topic":"staff"}"#),
            Inbound::Invalid {
                topic: Some("staff".to_owned())
            }
        );
        for bad in ["", "ping", "[]", r#"{"type":1}"#, r#"{"topic":"staff"}"#] {
            assert_eq!(parse(bad), Inbound::Invalid { topic: None }, "{bad}");
        }
    }

    #[test]
    fn topik_dikelompokkan() {
        for known in [
            "staff".to_owned(),
            "internal".to_owned(),
            "platform:broadcast".to_owned(),
            format!("user:{ID}"),
            format!("exam:{ID}:students"),
        ] {
            assert_eq!(classify(&known), Topic::Known, "{known}");
        }
        let exam = ExamId::from_uuid(Uuid::parse_str(ID).unwrap());
        assert_eq!(
            classify(&format!("exam:{ID}:staff")),
            Topic::ExamStaff(exam)
        );
        let upper = format!("exam:{}:staff", exam.as_uuid().simple());
        assert_eq!(classify(&upper), Topic::Unknown, "bukan bentuk baku");
        assert_eq!(classify(&format!("t:{ID}:staff")), Topic::Foreign);
        for unknown in ["", "exam:1:staff", "user:", "staffs", "exam:x", "platform"] {
            assert_eq!(classify(unknown), Topic::Unknown, "{unknown}");
        }
    }

    #[test]
    fn galat_dan_reconnect_hint_memakai_amplop() {
        let at = OffsetDateTime::UNIX_EPOCH;
        let error: Value =
            serde_json::from_str(&error(Some("staff"), ErrorCode::Forbidden, at)).expect("json");
        assert_eq!(
            error,
            json!({"type": "error", "topic": "staff", "at": "1970-01-01T00:00:00.000Z",
                   "data": {"code": "forbidden"}})
        );
        let tenant = TenantId::from_uuid(Uuid::parse_str(ID).expect("uuid"));
        let hint: Value = serde_json::from_str(&reconnect_hint(tenant, at)).expect("json");
        assert_eq!(
            hint,
            json!({"type": "reconnect_hint", "tenant_id": ID, "topic": null, "seq": null,
                   "at": "1970-01-01T00:00:00.000Z", "data": {}})
        );
    }

    #[test]
    fn kepala_amplop_dibaca() {
        let head = Head::parse(&format!(
            r#"{{"type":"force_logout","tenant_id":"x","topic":"user:1","seq":4,"at":"2026-12-01T08:15:02.120Z","data":{{"session_id":"{ID}"}}}}"#
        ))
        .expect("head");
        assert_eq!(head.kind, "force_logout");
        assert_eq!(head.session_id(), Uuid::parse_str(ID).ok());
        let now = OffsetDateTime::parse("2026-12-01T08:15:03.120Z", &Rfc3339).expect("now");
        assert_eq!(head.age(now), Some(1.0));
        assert!(Head::parse("bukan json").is_none());
    }
}
