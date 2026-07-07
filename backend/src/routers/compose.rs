//! compose API(M1c 最小版)

use std::collections::HashMap;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::compose::{ComposeError, compose};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/compose", post(handle))
}

#[derive(Deserialize)]
struct ComposeRequest {
    slots: HashMap<String, Vec<String>>,
}

/// POST /api/compose — スロット構造を直列化してトークン情報を返す
/// compose は CPU 軽量(数百トークンの BPE)のため `spawn_blocking` は使わない(spec §3)
async fn handle(Json(req): Json<ComposeRequest>) -> Response {
    match compose(&req.slots) {
        Ok(out) => Json(out).into_response(),
        Err(ComposeError::UnknownSlot(slot)) => error_response(
            StatusCode::BAD_REQUEST,
            "unknown-slot",
            &format!("不明なスロット: {slot}"),
        ),
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::services::catalog::Catalog;
    use crate::state::AppState;
    use crate::test_support::build_test_catalog;

    async fn post_json(path: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(AppState {
            catalog: Catalog::new(&cat.path),
        });
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn composeAPIが直列化結果とトークン情報を返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"slots": {"attire": ["school uniform"], "expression": ["smile"]}}),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        // expression(#5) が attire(#6) より先。smile=1 + school uniform=2 + カンマ1 = 4
        assert_eq!(json["prompt"], "smile, school uniform");
        assert_eq!(json["tokens"]["total"], 4);
        assert_eq!(json["tokens"]["chunks"], serde_json::json!([4]));
    }

    #[tokio::test]
    async fn 未知スロットは400とunknown_slotを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"slots": {"negative": ["lowres"]}}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-slot");
    }

    #[tokio::test]
    async fn 空のslotsは空プロンプトを返す() {
        let (status, json) = post_json("/api/compose", serde_json::json!({"slots": {}})).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["prompt"], "");
        assert_eq!(json["tokens"]["total"], 0);
        assert_eq!(json["tokens"]["chunks"], serde_json::json!([]));
    }
}
