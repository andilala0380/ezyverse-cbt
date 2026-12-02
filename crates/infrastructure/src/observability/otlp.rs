//! Pembungkus exporter span OTLP yang meredaksi atribut sensitif sebelum dikirim ke kolektor.
//! BE §16 mewajibkan redaksi di formatter log; field yang sama juga menjadi atribut span lewat
//! `tracing-opentelemetry`, jadi redaksi yang sama diterapkan di sini.

use std::time::Duration;

use opentelemetry::{KeyValue, Value};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{SpanData, SpanExporter};

use super::redact::{REDACTED, is_sensitive};

#[derive(Debug)]
pub(crate) struct RedactingExporter<E>(pub(crate) E);

fn redact(attributes: &mut [KeyValue]) {
    for attribute in attributes {
        if is_sensitive(attribute.key.as_str()) {
            attribute.value = Value::from(REDACTED);
        }
    }
}

impl<E: SpanExporter> SpanExporter for RedactingExporter<E> {
    fn export(
        &self,
        mut batch: Vec<SpanData>,
    ) -> impl std::future::Future<Output = OTelSdkResult> + Send {
        for span in &mut batch {
            redact(&mut span.attributes);
            for event in &mut span.events.events {
                redact(&mut event.attributes);
            }
        }
        self.0.export(batch)
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.0.force_flush()
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.0.set_resource(resource);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, PoisonError};

    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::error::OTelSdkResult;
    use opentelemetry_sdk::trace::{SdkTracerProvider, SpanData, SpanExporter};
    use tracing_subscriber::layer::SubscriberExt;

    use super::RedactingExporter;

    /// Exporter tiruan di memori: menyimpan span yang diterima, tanpa jaringan.
    #[derive(Clone, Debug, Default)]
    struct Collect(Arc<Mutex<Vec<SpanData>>>);

    impl SpanExporter for Collect {
        async fn export(&self, batch: Vec<SpanData>) -> OTelSdkResult {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(batch);
            Ok(())
        }
    }

    const SECRET: &str = "nilai-rahasia-123";

    #[test]
    fn exported_spans_and_events_are_redacted() {
        let collected = Collect::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(RedactingExporter(collected.clone()))
            .build();
        let subscriber = tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("uji")));

        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("login", password = SECRET, username = "siswa01");
            let _guard = span.enter();
            tracing::info!(api_key = SECRET, "kunci");
        });
        provider.shutdown().expect("provider berhenti");

        let spans = collected.0.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(spans.len(), 1);
        let rendered = format!("{spans:?}");
        assert!(
            !rendered.contains(SECRET),
            "nilai rahasia diekspor: {rendered}"
        );

        let attribute = |name: &str| {
            spans[0]
                .attributes
                .iter()
                .find(|kv| kv.key.as_str() == name)
                .map(|kv| kv.value.to_string())
        };
        assert_eq!(attribute("password").as_deref(), Some("[REDACTED]"));
        assert_eq!(attribute("username").as_deref(), Some("siswa01"));

        let event = &spans[0].events.events[0];
        let api_key = event
            .attributes
            .iter()
            .find(|kv| kv.key.as_str() == "api_key");
        assert_eq!(
            api_key.map(|kv| kv.value.to_string()).as_deref(),
            Some("[REDACTED]")
        );
    }
}
