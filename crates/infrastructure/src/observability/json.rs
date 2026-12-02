//! Layer log JSON satu baris per event (PRD 10.6) dengan redaksi field sensitif (BE §16).
//!
//! Formatter JSON bawaan `tracing-subscriber` tidak bisa disisipi redaksi untuk field event,
//! jadi layer ini menyusun JSON sendiri:
//! `{"timestamp", "level", "target", "fields": {...}, "spans": [{"name", "fields"}]}`.

use std::fmt;
use std::io::Write as _;

use serde_json::{Map, Value, json};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::{FormatTime, UtcTime};
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

use super::redact::{REDACTED, is_sensitive};

pub(crate) struct JsonLogLayer<W> {
    make_writer: W,
    timer: UtcTime<time::format_description::well_known::Rfc3339>,
}

impl<W> JsonLogLayer<W> {
    pub(crate) fn new(make_writer: W) -> Self {
        Self {
            make_writer,
            timer: UtcTime::rfc_3339(),
        }
    }
}

/// Field span yang sudah diredaksi, disimpan di extension span.
struct SpanFields(Map<String, Value>);

struct RedactingVisitor<'a>(&'a mut Map<String, Value>);

impl RedactingVisitor<'_> {
    fn insert(&mut self, field: &Field, value: Value) {
        let value = if is_sensitive(field.name()) {
            Value::from(REDACTED)
        } else {
            value
        };
        self.0.insert(field.name().to_owned(), value);
    }
}

impl Visit for RedactingVisitor<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.insert(field, Value::from(format!("{value:?}")));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.insert(field, Value::from(value));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.insert(field, Value::from(value));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.insert(field, Value::from(value));
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.insert(field, Value::from(value));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.insert(field, Value::from(value));
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        self.insert(field, Value::from(value.to_string()));
    }
}

impl<S, W> Layer<S> for JsonLogLayer<W>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    W: for<'w> MakeWriter<'w> + 'static,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = Map::new();
        attrs.record(&mut RedactingVisitor(&mut fields));
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(SpanFields(fields));
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id)
            && let Some(SpanFields(fields)) = span.extensions_mut().get_mut::<SpanFields>()
        {
            values.record(&mut RedactingVisitor(fields));
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let mut fields = Map::new();
        event.record(&mut RedactingVisitor(&mut fields));

        let spans: Vec<Value> = ctx
            .event_scope(event)
            .map(|scope| {
                scope
                    .from_root()
                    .map(|span| {
                        let extensions = span.extensions();
                        let fields = extensions
                            .get::<SpanFields>()
                            .map(|SpanFields(f)| Value::Object(f.clone()))
                            .unwrap_or_else(|| json!({}));
                        json!({ "name": span.name(), "fields": fields })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let mut timestamp = String::new();
        // Gagal memformat waktu tidak boleh menghilangkan baris log; timestamp dibiarkan kosong.
        let _ = self.timer.format_time(&mut Writer::new(&mut timestamp));

        let metadata = event.metadata();
        let mut line = json!({
            "timestamp": timestamp,
            "level": metadata.level().as_str(),
            "target": metadata.target(),
            "fields": fields,
            "spans": spans,
        })
        .to_string();
        line.push('\n');
        // Log tidak punya tempat untuk melaporkan kegagalan tulis dirinya sendiri.
        let _ = self
            .make_writer
            .make_writer_for(metadata)
            .write_all(line.as_bytes());
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io;
    use std::sync::{Arc, Mutex, PoisonError};

    use serde_json::Value;
    use tracing_subscriber::fmt::MakeWriter;
    use tracing_subscriber::layer::SubscriberExt;

    use super::JsonLogLayer;

    /// Penampung keluaran log untuk tes.
    #[derive(Clone, Default)]
    pub(crate) struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Captured {
        pub(crate) fn text(&self) -> String {
            let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            String::from_utf8_lossy(&bytes).into_owned()
        }

        pub(crate) fn lines(&self) -> Vec<Value> {
            self.text()
                .lines()
                .map(|l| serde_json::from_str(l).expect("setiap baris log adalah JSON"))
                .collect()
        }
    }

    impl io::Write for Captured {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for Captured {
        type Writer = Captured;

        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    fn capture(f: impl FnOnce()) -> Captured {
        let out = Captured::default();
        let subscriber = tracing_subscriber::registry().with(JsonLogLayer::new(out.clone()));
        tracing::subscriber::with_default(subscriber, f);
        out
    }

    const SECRET: &str = "nilai-rahasia-123";

    #[test]
    fn sensitive_event_fields_never_reach_output() {
        struct Opaque;
        impl std::fmt::Debug for Opaque {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(SECRET)
            }
        }

        let out = capture(|| {
            tracing::info!(password = SECRET, "login");
            tracing::info!(token = %SECRET, secret = ?SECRET, "token");
            tracing::info!(authorization = SECRET, cookie = SECRET, "header");
            tracing::info!(card_password = SECRET, api_key = SECRET, "kartu");
            tracing::info!(value = ?Opaque, "jawaban");
            tracing::info!(Authorization = SECRET, "huruf besar");
        });

        let text = out.text();
        assert!(!text.contains(SECRET), "nilai rahasia bocor: {text}");
        let lines = out.lines();
        assert_eq!(lines.len(), 6);
        for line in &lines {
            for (name, value) in line["fields"].as_object().expect("fields objek") {
                if name != "message" {
                    assert_eq!(value, "[REDACTED]", "field {name}");
                }
            }
        }
    }

    #[test]
    fn sensitive_span_fields_never_reach_output() {
        let out = capture(|| {
            let span =
                tracing::info_span!("request", token = SECRET, user_id = tracing::field::Empty);
            let _guard = span.enter();
            span.record("user_id", "u-1");
            tracing::info!("di dalam span");
        });

        let text = out.text();
        assert!(!text.contains(SECRET), "nilai rahasia bocor: {text}");
        let line = &out.lines()[0];
        assert_eq!(line["spans"][0]["name"], "request");
        assert_eq!(line["spans"][0]["fields"]["token"], "[REDACTED]");
        assert_eq!(line["spans"][0]["fields"]["user_id"], "u-1");
    }

    #[test]
    fn line_has_documented_shape_and_keeps_safe_fields() {
        let out = capture(|| tracing::warn!(username = "siswa01", attempts = 3_u64, "gagal"));
        let line = &out.lines()[0];
        assert!(line["timestamp"].as_str().is_some_and(|t| t.ends_with('Z')));
        assert_eq!(line["level"], "WARN");
        assert!(line["target"].is_string());
        assert_eq!(line["fields"]["message"], "gagal");
        assert_eq!(line["fields"]["username"], "siswa01");
        assert_eq!(line["fields"]["attempts"], 3);
        assert_eq!(line["spans"], serde_json::json!([]));
    }
}
