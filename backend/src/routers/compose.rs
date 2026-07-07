//! compose API(M2a プリセット駆動版)

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::compose::{ComposeContext, ComposeError, SlotTagIn, compose};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/compose", post(handle))
}

#[derive(Deserialize)]
struct ComposeRequest {
    model: String,
    slots: HashMap<String, Vec<SlotTagIn>>,
}

/// POST /api/compose — プリセット駆動でスロット構造を直列化する
/// compose は CPU 軽量(数百トークンの BPE)のため `spawn_blocking` は使わない(spec §3)
async fn handle(State(state): State<AppState>, Json(req): Json<ComposeRequest>) -> Response {
    let Some(preset) = state.presets.get(&req.model) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-model",
            &format!("不明なモデルプリセット: {}", req.model),
        );
    };
    let ctx = ComposeContext {
        preset,
        aliases: &state.aliases,
    };
    match compose(&req.slots, &ctx) {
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

    use crate::test_support::{build_test_catalog, test_state};

    async fn post_json(path: &str, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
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
    async fn composeAPIがプリセット駆動で直列化する() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"attire": [{"name": "school uniform"}], "expression": [{"name": "smile", "weight": 0.8}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let prompt = json["prompt"].as_str().unwrap();
        assert!(prompt.starts_with("(smile:0.8), school uniform, masterpiece"));
    }

    #[tokio::test]
    async fn 不明なモデルは400とunknown_modelを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"model": "no-such", "slots": {}}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-model");
    }

    #[tokio::test]
    async fn qualityスロットは400とunknown_slotを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"model": "noobai-xl-vpred", "slots": {"quality": [{"name": "x"}]}}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-slot");
    }

    #[tokio::test]
    async fn composeAPIがネガとそのトークン情報を返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"expression": [{"name": "smile"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(json["negative"].as_str().unwrap().starts_with("lowres"));
        assert!(json["negative_tokens"]["total"].as_u64().unwrap() > 0);
        assert!(
            !json["negative_tokens"]["chunks"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn negativeスロットが受理されネガに追記される() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"negative": [{"name": "extra fingers"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(
            json["negative"]
                .as_str()
                .unwrap()
                .ends_with("extra fingers")
        );
    }
}
