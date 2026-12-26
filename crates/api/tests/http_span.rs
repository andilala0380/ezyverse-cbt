//! Span `http_request` (BE §16) berisi `request_id` dan pola rute.
//!
//! Harus menjadi satu-satunya tes di biner ini. `tracing` menyimpan minat setiap callsite untuk
//! seluruh proses, menurut subscriber thread yang pertama memakainya; tes lain yang melewati
//! `observe_http` tanpa subscriber dapat mematikan span ini secara permanen.

use std::sync::{Arc, Mutex, PoisonError};

use api::observability::observe_http;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn;
use axum::routing::get;
use tower::ServiceExt as _;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use uuid::Uuid;

/// Subscriber tiruan: menyimpan field span `http_request` yang dibuat.
#[derive(Clone, Default)]
struct SpanFields(Arc<Mutex<Vec<(String, String)>>>);

struct Collect<'a>(&'a mut Vec<(String, String)>);
impl Visit for Collect<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0.push((field.name().to_owned(), format!("{value:?}")));
    }
}

impl tracing::Subscriber for SpanFields {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, attrs: &Attributes<'_>) -> Id {
        if attrs.metadata().name() == "http_request" {
            let mut fields = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            attrs.record(&mut Collect(&mut fields));
        }
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &tracing::Event<'_>) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

#[tokio::test]
async fn span_has_request_id_and_route_pattern() {
    let fields = SpanFields::default();
    let _default = tracing::subscriber::set_default(fields.clone());

    let app = Router::new()
        .route("/items/{id}", get(|| async { StatusCode::NO_CONTENT }))
        .layer(from_fn(observe_http));
    let response = app
        .oneshot(
            Request::get("/items/42")
                .body(Body::empty())
                .expect("request uji valid"),
        )
        .await
        .expect("router uji tidak gagal");
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let fields = fields.0.lock().unwrap_or_else(PoisonError::into_inner);
    let get = |name: &str| {
        fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(get("route").as_deref(), Some("/items/{id}"));
    let request_id = get("request_id").expect("request_id ada");
    let parsed = Uuid::parse_str(&request_id).expect("request_id berupa UUID");
    assert_eq!(parsed.get_version_num(), 7);
    assert!(
        get("tenant_id").is_none(),
        "tenant_id diisi resolver lewat record, bukan saat dibuat"
    );
}
