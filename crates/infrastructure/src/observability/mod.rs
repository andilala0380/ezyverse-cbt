//! Observability dasar (BE §16, PRD 10.6): log JSON beredaksi ke stdout, trace OTLP opsional,
//! dan exporter metrik Prometheus di listener terpisah (Q-012).

mod json;
mod otlp;
mod redact;

use std::net::SocketAddr;

use metrics::{Unit, describe_counter, describe_gauge, describe_histogram};
use metrics_exporter_prometheus::{BuildError, PrometheusBuilder};
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::{ExporterBuildError, WithExportConfig as _};
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::SdkTracerProvider;
use shared::metrics as m;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::ParseError;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::{SubscriberInitExt as _, TryInitError};

use self::json::JsonLogLayer;
use self::otlp::RedactingExporter;

/// Bucket bawaan klien Prometheus (detik), dipakai untuk semua histogram BE §16.
const PROMETHEUS_DEFAULT_BUCKETS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

pub struct ObservabilityConfig<'a> {
    /// Nama binary, misalnya `ezcbt-api`; menjadi `service.name` di trace.
    pub service_name: &'static str,
    /// Filter level log, dari `RUST_LOG` (bawaan `info`, Q-014).
    pub log_filter: &'a str,
    /// `OTEL_EXPORTER_OTLP_ENDPOINT` (BE §4); kosong = trace tidak diekspor.
    pub otlp_endpoint: Option<&'a str>,
    /// `METRICS_LISTEN_ADDR` (bawaan `127.0.0.1:9464`, Q-012); hanya di jaringan privat.
    pub metrics_listen_addr: SocketAddr,
}

#[derive(Debug, thiserror::Error)]
pub enum ObservabilityError {
    #[error("filter log (RUST_LOG) tidak valid: {0}")]
    LogFilter(#[from] ParseError),
    #[error("exporter trace OTLP gagal dibuat: {0}")]
    Otlp(#[from] ExporterBuildError),
    #[error("exporter metrik Prometheus gagal dipasang: {0}")]
    Metrics(#[from] BuildError),
    #[error("subscriber tracing global sudah terpasang: {0}")]
    Subscriber(#[from] TryInitError),
}

/// Simpan selama proses berjalan; saat di-drop, span yang tertunda dikirim ke kolektor.
#[must_use = "observability berhenti mengekspor trace saat guard di-drop"]
pub struct ObservabilityGuard {
    tracer_provider: Option<SdkTracerProvider>,
}

impl Drop for ObservabilityGuard {
    fn drop(&mut self) {
        if let Some(provider) = self.tracer_provider.take()
            && let Err(err) = provider.shutdown()
        {
            tracing::warn!(error = %err, "trace OTLP gagal di-flush saat berhenti");
        }
    }
}

/// Dipanggil sekali di awal `main` setiap binary.
pub fn init(config: ObservabilityConfig<'_>) -> Result<ObservabilityGuard, ObservabilityError> {
    let filter = EnvFilter::try_new(config.log_filter)?;
    let tracer_provider = config
        .otlp_endpoint
        .map(|endpoint| tracer_provider(config.service_name, endpoint))
        .transpose()?;
    let otel_layer = tracer_provider.as_ref().map(|provider| {
        tracing_opentelemetry::layer().with_tracer(provider.tracer(config.service_name))
    });

    tracing_subscriber::registry()
        .with(filter)
        .with(JsonLogLayer::new(std::io::stdout))
        .with(otel_layer)
        .try_init()?;

    PrometheusBuilder::new()
        .with_http_listener(config.metrics_listen_addr)
        .set_buckets(&PROMETHEUS_DEFAULT_BUCKETS)?
        .install()?;
    describe_metrics();

    Ok(ObservabilityGuard { tracer_provider })
}

fn tracer_provider(
    service_name: &'static str,
    endpoint: &str,
) -> Result<SdkTracerProvider, ExporterBuildError> {
    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_http()
        .with_endpoint(traces_endpoint(endpoint))
        .build()?;
    Ok(SdkTracerProvider::builder()
        .with_batch_exporter(RedactingExporter(exporter))
        .with_resource(Resource::builder().with_service_name(service_name).build())
        .build())
}

/// `OTEL_EXPORTER_OTLP_ENDPOINT` adalah alamat dasar; jalur sinyal trace ditambahkan sesuai
/// spesifikasi OTLP/HTTP.
fn traces_endpoint(base: &str) -> String {
    format!("{}/v1/traces", base.trim_end_matches('/'))
}

fn describe_metrics() {
    describe_histogram!(
        m::HTTP_REQUEST_DURATION_SECONDS,
        Unit::Seconds,
        "Durasi request HTTP"
    );
    describe_histogram!(
        m::ANSWER_SAVE_DURATION_SECONDS,
        Unit::Seconds,
        "Durasi simpan jawaban"
    );
    describe_counter!(
        m::ANSWER_STALE_WRITES_TOTAL,
        "Jawaban versi lama yang diabaikan"
    );
    describe_gauge!(m::WS_CONNECTIONS, "Koneksi WebSocket aktif");
    describe_histogram!(
        m::WS_EVENT_LATENCY_SECONDS,
        Unit::Seconds,
        "Latensi event WebSocket"
    );
    describe_counter!(
        m::WS_QUEUE_OVERFLOW_TOTAL,
        "Antrean keluar WebSocket yang penuh"
    );
    describe_counter!(m::AUTHZ_DECISIONS_TOTAL, "Keputusan otorisasi");
    describe_counter!(
        m::AUTHZ_DIVERGENCES_TOTAL,
        "Perbedaan keputusan kebijakan mode shadow"
    );
    describe_histogram!(
        m::AUTHZ_EVAL_DURATION_SECONDS,
        Unit::Seconds,
        "Durasi evaluasi otorisasi"
    );
    describe_gauge!(
        m::JOBS_LAG_SECONDS,
        Unit::Seconds,
        "Keterlambatan antrean job"
    );
    describe_gauge!(m::DB_POOL_IN_USE, "Koneksi pool database yang dipakai");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traces_endpoint_appends_signal_path() {
        assert_eq!(
            traces_endpoint("http://otel:4318"),
            "http://otel:4318/v1/traces"
        );
        assert_eq!(
            traces_endpoint("http://otel:4318/"),
            "http://otel:4318/v1/traces"
        );
    }

    #[test]
    fn invalid_log_filter_is_rejected_before_anything_is_installed() {
        let result = init(ObservabilityConfig {
            service_name: "ezcbt-uji",
            log_filter: "info,[",
            otlp_endpoint: None,
            metrics_listen_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        });
        assert!(matches!(result, Err(ObservabilityError::LogFilter(_))));
    }

    /// Satu-satunya tes yang memasang subscriber dan recorder global di binary tes ini.
    #[test]
    fn init_installs_logging_otlp_and_metrics() {
        let guard = init(ObservabilityConfig {
            service_name: "ezcbt-uji",
            log_filter: "info",
            otlp_endpoint: Some("http://127.0.0.1:4318"),
            metrics_listen_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        })
        .expect("init berhasil tanpa koneksi ke kolektor");
        assert!(guard.tracer_provider.is_some());
    }
}
