//! compose API(M2a プリセット駆動版 + M2b 検証統合)

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::routers::support::error_response;
use crate::services::compose::{
    ComposeContext, ComposeError, ComposeOutput, LoraIn, SlotTagIn, canonicalize, lora_suffix,
    serialize_board,
};
use crate::services::validate::{Profile, ValidateContext, Warning, validate};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/compose", post(handle))
}

#[derive(Deserialize)]
struct ComposeRequest {
    model: String,
    /// 出力先プロファイル(省略時 = a1111。連結系/切り捨て系で警告の重大度が変わる)
    #[serde(default)]
    profile: Option<String>,
    slots: HashMap<String, Vec<SlotTagIn>>,
    /// `LoRA` 参照列(省略可。プロンプト本文・トークン計数とは独立の別レーン — M3 設計 §7)
    #[serde(default)]
    loras: Vec<LoraIn>,
}

#[derive(Serialize)]
struct ComposeResponse {
    #[serde(flatten)]
    output: ComposeOutput,
    warnings: Vec<Warning>,
    /// `LoRA` 参照列を A1111 記法へ直列化したもの(ルーター層で付加。空なら ""。トークン計数外)
    lora_suffix: String,
}

/// POST /api/compose — プリセット駆動でスロット構造を直列化し、検証結果を warnings に載せる
/// compose/validate は CPU 軽量のため `spawn_blocking` は使わない(spec §3)
async fn handle(State(state): State<AppState>, Json(req): Json<ComposeRequest>) -> Response {
    let Some(preset) = state.presets.get(&req.model) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-model",
            &format!("不明なモデルプリセット: {}", req.model),
        );
    };
    let profile = match req.profile.as_deref() {
        None => Profile::A1111,
        Some(s) => match Profile::parse(s) {
            Some(p) => p,
            None => {
                return error_response(
                    StatusCode::BAD_REQUEST,
                    "unknown-profile",
                    &format!("不明な出力先プロファイル: {s}"),
                );
            }
        },
    };
    let ctx = ComposeContext {
        preset,
        aliases: &state.aliases,
    };
    let board = match canonicalize(&req.slots, &ctx) {
        Ok(board) => board,
        Err(ComposeError::UnknownSlot(slot)) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "unknown-slot",
                &format!("不明なスロット: {slot}"),
            );
        }
    };
    let output = serialize_board(&board, &ctx);
    let warnings = validate(
        &board,
        &output,
        &ValidateContext {
            preset,
            rules: &state.rules,
            vocabulary: &state.vocabulary,
            seeds: &state.slot_seeds,
            styles: &state.styles,
            profile,
            loras: &req.loras,
        },
    );
    let lora_suffix = lora_suffix(&req.loras);
    Json(ComposeResponse {
        output,
        warnings,
        lora_suffix,
    })
    .into_response()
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

    #[tokio::test]
    async fn composeAPIがwarningsを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"expression": [{"name": "smile"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(json["warnings"].as_array().is_some());
    }

    #[tokio::test]
    async fn 不明なプロファイルは400とunknown_profileを返す() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"model": "noobai-xl-vpred", "profile": "sd-webui", "slots": {}}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-profile");
    }

    #[tokio::test]
    async fn 方言タグの警告がAPI経由で返る() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"style": [{"name": "score_9"}]}
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let warnings = json["warnings"].as_array().unwrap();
        let dialect = warnings.iter().find(|w| w["rule"] == "dialect-mix");
        assert!(dialect.is_some(), "dialect-mix が返ること: {warnings:?}");
        let w = dialect.unwrap();
        assert_eq!(w["severity"], "error");
        // targets はリクエスト時の表記(source)
        assert_eq!(w["targets"][0]["tag"], "score_9");
        assert_eq!(w["fix"]["action"], "remove_tags");
    }

    #[tokio::test]
    async fn lorasを渡すとlora_suffixがA1111記法で返る() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {},
                "loras": [{"name": "HS-Rhapsodic", "model_weight": 0.7, "clip_weight": 0.4}]
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["lora_suffix"], "<lora:HS-Rhapsodic:0.7:0.4>");
    }

    #[tokio::test]
    async fn loras省略時はlora_suffixが空文字になる() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({"model": "noobai-xl-vpred", "slots": {}}),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["lora_suffix"], "");
    }

    #[tokio::test]
    async fn loras合計が上限超過だとlora_overload警告が返る() {
        let (status, json) = post_json(
            "/api/compose",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {},
                "loras": [
                    {"name": "a", "model_weight": 0.8, "clip_weight": 0.5},
                    {"name": "b", "model_weight": 0.8, "clip_weight": 0.5}
                ]
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let warnings = json["warnings"].as_array().unwrap();
        let hit = warnings.iter().find(|w| w["rule"] == "lora-overload");
        assert!(hit.is_some(), "lora-overload が返ること: {warnings:?}");
    }
}
