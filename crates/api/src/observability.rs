//! Span dan metrik per request HTTP (BE §16).
//!
//! Setiap request mendapat span `http_request` dengan `request_id` (UUID v7), `route` (pola rute,
//! bukan path mentah agar kardinalitas terbatas dan ID tidak masuk ke label), serta `tenant_id` dan
//! `user_id` yang diisi middleware tenant (F0-06) dan autentikasi (F0-10). Body tidak dicatat.

use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request};
use axum::middleware::Next;
use axum::response::Response;
use shared::metrics::HTTP_REQUEST_DURATION_SECONDS;
use tracing::Instrument as _;
use tracing::field::Empty;
use uuid::Uuid;

use crate::tenancy::ResolvedTenant;

/// Label `route` untuk request yang tidak cocok dengan rute mana pun.
const UNMATCHED_ROUTE: &str = "unmatched";

/// Pasang dengan `Router::layer(axum::middleware::from_fn(observe_http))`.
pub async fn observe_http(request: Request, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or(UNMATCHED_ROUTE, MatchedPath::as_str)
        .to_owned();
    let span = tracing::info_span!(
        "http_request",
        request_id = %Uuid::now_v7(),
        route = %route,
        tenant_id = Empty,
        user_id = Empty,
    );
    let started = Instant::now();
    let response = next.run(request).instrument(span).await;
    let tenant = response
        .extensions()
        .get::<ResolvedTenant>()
        .map(|t| t.0.to_string())
        .unwrap_or_default();
    record_request(
        &route,
        response.status().as_u16(),
        &tenant,
        started.elapsed(),
    );
    response
}

/// Label `tenant` kosong untuk request tanpa konteks tenant (host platform, pendaftaran, atau
/// request yang ditolak resolver).
fn record_request(route: &str, status: u16, tenant: &str, elapsed: Duration) {
    metrics::histogram!(
        HTTP_REQUEST_DURATION_SECONDS,
        "route" => route.to_owned(),
        "status" => status.to_string(),
        "tenant" => tenant.to_owned(),
    )
    .record(elapsed.as_secs_f64());
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex, PoisonError};

    use metrics::{
        Counter, Gauge, Histogram, Key, KeyName, Metadata, Recorder, SharedString, Unit,
    };

    use super::record_request;

    /// Recorder metrik tiruan: mencatat kunci (nama + label) setiap histogram dan counter yang diisi.
    #[derive(Clone, Default)]
    pub(crate) struct Keys(Arc<Mutex<Vec<String>>>);

    impl Keys {
        fn push(&self, key: &Key) {
            let labels: Vec<String> = key
                .labels()
                .map(|l| format!("{}={}", l.key(), l.value()))
                .collect();
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(format!("{}{{{}}}", key.name(), labels.join(",")));
        }

        pub(crate) fn recorded(&self) -> Vec<String> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    impl Recorder for Keys {
        fn describe_counter(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}
        fn describe_gauge(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}
        fn describe_histogram(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}
        fn register_counter(&self, key: &Key, _: &Metadata<'_>) -> Counter {
            self.push(key);
            Counter::noop()
        }
        fn register_gauge(&self, _: &Key, _: &Metadata<'_>) -> Gauge {
            Gauge::noop()
        }
        fn register_histogram(&self, key: &Key, _: &Metadata<'_>) -> Histogram {
            self.push(key);
            Histogram::noop()
        }
    }

    #[test]
    fn records_histogram_with_route_status_and_tenant_labels() {
        let keys = Keys::default();
        metrics::with_local_recorder(&keys, || {
            record_request("/items/{id}", 404, "", std::time::Duration::from_millis(5));
            record_request(
                "/x",
                200,
                "0193a000-0000-7000-8000-00000000a001",
                std::time::Duration::from_millis(5),
            );
        });
        assert_eq!(
            keys.recorded(),
            [
                "http_request_duration_seconds{route=/items/{id},status=404,tenant=}",
                "http_request_duration_seconds{route=/x,status=200,tenant=0193a000-0000-7000-8000-00000000a001}",
            ]
        );
    }
}
