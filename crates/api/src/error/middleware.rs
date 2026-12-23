//! Middleware yang menyesuaikan bahasa `message` pada respons galat (BE §7.1).

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::CONTENT_LENGTH;
use axum::middleware::Next;
use axum::response::Response;

use super::{ErrorParts, Lang};

/// Pasang dengan `axum::middleware::from_fn(localize_errors)` di router utama.
pub async fn localize_errors(request: Request, next: Next) -> Response {
    let lang = Lang::from_headers(request.headers());
    let mut response = next.run(request).await;
    if lang != Lang::default()
        && let Some(parts) = response.extensions().get::<ErrorParts>()
    {
        let body = parts.envelope(lang).to_string();
        response.headers_mut().remove(CONTENT_LENGTH);
        *response.body_mut() = Body::from(body);
    }
    response
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode, header};
    use axum::middleware::from_fn;
    use axum::routing::get;
    use serde_json::{Value, json};
    use shared::error::{AppError, FieldError, RateLimitCode};
    use tower::ServiceExt;

    use super::localize_errors;
    use crate::error::ApiError;
    use crate::error::status::tests::samples;

    fn app() -> Router {
        Router::new()
            .route("/ok", get(|| async { "ok" }))
            .route(
                "/internal",
                get(|| async {
                    Err::<(), _>(ApiError::from(AppError::internal(
                        "koneksi gagal: password=rahasia",
                    )))
                }),
            )
            .route(
                "/not-found",
                get(|| async { Err::<(), _>(ApiError::from(AppError::not_found("exam"))) }),
            )
            .route(
                "/rate-limited",
                get(|| async {
                    Err::<(), _>(ApiError::from(AppError::RateLimited {
                        code: RateLimitCode::TokenRateLimited,
                        retry_after: 900,
                        details: serde_json::Value::Null,
                    }))
                }),
            )
            .route(
                "/validation",
                get(|| async {
                    Err::<(), _>(ApiError::from(AppError::validation(vec![FieldError {
                        field: "username".to_owned(),
                        code: "required".to_owned(),
                    }])))
                }),
            )
            .layer(from_fn(localize_errors))
    }

    async fn call(path: &str, lang: Option<&str>) -> (StatusCode, header::HeaderMap, String) {
        let mut request = Request::get(path);
        if let Some(lang) = lang {
            request = request.header(header::ACCEPT_LANGUAGE, lang);
        }
        let response = app()
            .oneshot(request.body(Body::empty()).expect("request uji valid"))
            .await
            .expect("router uji tidak gagal");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body terbaca");
        (
            status,
            headers,
            String::from_utf8(bytes.to_vec()).expect("body UTF-8"),
        )
    }

    fn json_of(body: &str) -> Value {
        serde_json::from_str(body).expect("body JSON")
    }

    #[tokio::test]
    async fn internal_error_hides_detail() {
        let (status, _, body) = call("/internal", None).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!body.contains("rahasia"), "body membocorkan detail: {body}");
        assert!(!body.contains("koneksi"), "body membocorkan detail: {body}");
        assert_eq!(
            json_of(&body),
            json!({
                "code": "internal_error",
                "message": "Terjadi kesalahan pada server. Silakan coba lagi.",
                "details": {}
            })
        );
    }

    #[tokio::test]
    async fn message_follows_accept_language() {
        let (status, _, body) = call("/not-found", Some("en-US,en;q=0.9")).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            json_of(&body),
            json!({
                "code": "not_found",
                "message": "The requested data was not found.",
                "details": { "entity": "exam" }
            })
        );

        let (_, _, body) = call("/not-found", Some("fr")).await;
        assert_eq!(json_of(&body)["message"], "Data tidak ditemukan.");
    }

    #[tokio::test]
    async fn rate_limited_sets_retry_after() {
        let (status, headers, body) = call("/rate-limited", Some("en")).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(headers[header::RETRY_AFTER], "900");
        assert_eq!(json_of(&body)["code"], "token_rate_limited");
    }

    #[tokio::test]
    async fn validation_carries_fields() {
        let (status, _, body) = call("/validation", None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            json_of(&body)["details"],
            json!({ "fields": [{ "field": "username", "code": "required" }] })
        );
    }

    #[tokio::test]
    async fn success_response_is_untouched() {
        let (status, _, body) = call("/ok", Some("en")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "ok");
    }

    #[tokio::test]
    async fn every_error_has_envelope() {
        use axum::response::IntoResponse;

        for err in samples() {
            let code = err.code().as_str();
            let response = ApiError::from(err).into_response();
            let bytes = to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("body terbaca");
            let body: Value = serde_json::from_slice(&bytes).expect("body JSON");
            assert_eq!(body["code"], code);
            assert!(
                body["message"].as_str().is_some_and(|m| !m.is_empty()),
                "{code}"
            );
            assert!(body["details"].is_object(), "{code}");
        }
    }
}
