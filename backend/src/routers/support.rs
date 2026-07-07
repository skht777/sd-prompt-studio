//! ルーター共通ヘルパ

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// 共通エラーモデル {"error", "code"}(spec-architecture)
#[must_use]
pub fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": message, "code": code })),
    )
        .into_response()
}
