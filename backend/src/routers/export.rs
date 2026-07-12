//! export API(M4b — m4-design §5)

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::compose::{ComposeContext, ComposeError, LoraIn, SlotTagIn};
use crate::services::export::{ExportError, ExportFormat, ExportInput, export};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/export", post(handle))
}

#[derive(Deserialize)]
struct ExportRequest {
    model: String,
    slots: HashMap<String, Vec<SlotTagIn>>,
    /// `LoRA` 参照列(省略時は空 = loras: [] と同義)
    #[serde(default)]
    loras: Vec<LoraIn>,
    format: String,
    /// format=json の recipe.json にのみ使う(省略時はキーごと省く)
    #[serde(default)]
    name: Option<String>,
    /// フロント付与の ISO 8601(backend は時刻を生成しない — recipes と同方針)
    #[serde(default)]
    exported_at: Option<String>,
}

/// POST /api/export — ボードを 3 形式のファイル集合へ変換する。
/// validate は回さない(警告があってもエクスポート成立 — m4-design §5)。
/// CPU 軽量な純粋変換のため `spawn_blocking` は使わない(compose と同方針)
async fn handle(State(state): State<AppState>, Json(req): Json<ExportRequest>) -> Response {
    let Some(preset) = state.presets.get(&req.model) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-model",
            &format!("不明なモデルプリセット: {}", req.model),
        );
    };
    let Some(format) = ExportFormat::parse(&req.format) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-format",
            &format!("不明なエクスポート形式: {}", req.format),
        );
    };
    let ctx = ComposeContext {
        preset,
        aliases: &state.aliases,
    };
    let input = ExportInput {
        slots: &req.slots,
        loras: &req.loras,
        format,
        name: req.name.as_deref(),
        exported_at: req.exported_at.as_deref(),
    };
    match export(&input, &ctx) {
        Ok(out) => Json(out).into_response(),
        Err(ExportError::Compose(ComposeError::UnknownSlot(slot))) => error_response(
            StatusCode::BAD_REQUEST,
            "unknown-slot",
            &format!("不明なスロット: {slot}"),
        ),
        Err(ExportError::Json(e)) => {
            tracing::error!("recipe.json の直列化に失敗: {e}");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "export-serialize",
                "エクスポートの直列化に失敗しました",
            )
        }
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
    async fn exportAPIがtext形式のファイルを返す() {
        let (status, json) = post_json(
            "/api/export",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"attire": [{"name": "school uniform"}]},
                "loras": [{"name": "TestLoRA", "model_weight": 0.7, "clip_weight": 0.4}],
                "format": "text"
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let content = json["files"]["prompt.txt"].as_str().unwrap();
        assert!(content.contains("school uniform"));
        assert!(content.contains("Negative prompt:"));
        assert!(content.contains("# CFG "));
        assert!(content.contains("<lora:TestLoRA:0.7:0.4>"));
        assert!(json["notes"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn exportAPIがwildcard形式のテンプレと軸ファイルを返す() {
        let (status, json) = post_json(
            "/api/export",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"attire": [{"name": "school uniform"}]},
                "format": "wildcard"
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        assert!(
            json["files"]["prompt-template.txt"]
                .as_str()
                .unwrap()
                .contains("__sdps/attire__")
        );
        assert!(json["files"]["sdps/attire.txt"].as_str().is_some());
        assert!(!json["notes"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn exportAPIがjson形式でnameとexported_atを透過する() {
        let (status, json) = post_json(
            "/api/export",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"expression": [{"name": "smile"}]},
                "format": "json",
                "name": "テスト",
                "exported_at": "2026-07-13T00:00:00.000Z"
            }),
        )
        .await;

        assert_eq!(status, StatusCode::OK);
        let recipe: serde_json::Value =
            serde_json::from_str(json["files"]["recipe.json"].as_str().unwrap()).unwrap();
        assert_eq!(recipe["schema"], "sd-prompt-studio/recipe@1");
        assert_eq!(recipe["name"], "テスト");
        assert_eq!(recipe["exported_at"], "2026-07-13T00:00:00.000Z");
    }

    #[tokio::test]
    async fn 不明なモデルは400とunknown_modelを返す() {
        let (status, json) = post_json(
            "/api/export",
            serde_json::json!({"model": "no-such", "slots": {}, "format": "text"}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-model");
    }

    #[tokio::test]
    async fn 不明なformatは400とunknown_formatを返す() {
        let (status, json) = post_json(
            "/api/export",
            serde_json::json!({"model": "noobai-xl-vpred", "slots": {}, "format": "zip"}),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-format");
    }

    #[tokio::test]
    async fn 未知スロットは400とunknown_slotを返す() {
        let (status, json) = post_json(
            "/api/export",
            serde_json::json!({
                "model": "noobai-xl-vpred",
                "slots": {"hairstyle": [{"name": "bob cut"}]},
                "format": "json"
            }),
        )
        .await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-slot");
    }
}
