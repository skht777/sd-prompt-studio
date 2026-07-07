//! decompose API — 既存プロンプト文字列の逆分解(M2 設計 §7)

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::catalog::CatalogError;
use crate::services::decompose::{DecomposeContext, decompose};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/decompose", post(handle))
}

#[derive(Deserialize)]
struct DecomposeRequest {
    text: String,
    model: String,
}

/// POST /api/decompose — catalog 照会(rusqlite 同期)を伴うため `spawn_blocking` で実行する
async fn handle(State(state): State<AppState>, Json(req): Json<DecomposeRequest>) -> Response {
    let Some(preset) = state.presets.get(&req.model).cloned() else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "unknown-model",
            &format!("不明なモデルプリセット: {}", req.model),
        );
    };
    let catalog = state.catalog.clone();
    let aliases = state.aliases.clone();
    let seeds = state.slot_seeds.clone();
    let rules = state.rules.clone();
    let result = tokio::task::spawn_blocking(move || {
        decompose(
            &req.text,
            &catalog,
            &DecomposeContext {
                preset: &preset,
                aliases: &aliases,
                seeds: &seeds,
                rules: &rules,
            },
        )
    })
    .await;
    match result {
        Ok(Ok(outcome)) => Json(outcome).into_response(),
        // catalog 不在は一時的な状態(pipeline 未実行)のため 503 を返す
        Ok(Err(CatalogError::Open(e))) => error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "catalog-unavailable",
            &format!("カタログを開けません: {e}"),
        ),
        Ok(Err(e)) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "catalog-error",
            &e.to_string(),
        ),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "catalog-error",
            &e.to_string(),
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

    async fn post_json(body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/decompose")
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
    async fn decomposeAPIがスロット構造とnotesを返す() {
        let (status, json) = post_json(serde_json::json!({
            "text": "1girl, seifuku, (smile:0.8), masterpiece",
            "model": "noobai-xl-vpred"
        }))
        .await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["slots"]["subject"][0]["name"], "1girl");
        assert_eq!(json["slots"]["attire"][0]["name"], "school uniform");
        assert_eq!(json["slots"]["expression"][0]["weight"], 0.8);
        // 実プリセットの品質タグ masterpiece は除去され notes へ
        assert!(
            json["notes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n.as_str().unwrap().contains("品質タグ"))
        );
        // escape 警告なしのケースでも warnings フィールドは常に配列で返る
        assert!(json["warnings"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn 不明なモデルは400を返す() {
        let (status, json) =
            post_json(serde_json::json!({"text": "1girl", "model": "no-such"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-model");
    }
}
