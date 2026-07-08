//! モデルプリセット・静的シードの配信 API(M2 設計 §3)

use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/presets/models", get(models))
        .route("/seeds/slots", get(slot_seeds))
        .route("/seeds/expressions", get(expression_seeds))
        .route("/seeds/styles", get(style_seeds))
}

/// GET /api/presets/models — プリセット一覧(ファイル名昇順。先頭が UI の既定選択)
async fn models(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.presets.all().to_vec())
}

/// GET /api/seeds/slots — subject/rating の静的シード
async fn slot_seeds(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.slot_seeds.as_ref().clone())
}

/// GET /api/seeds/expressions — 表情辞書 + デザイナー用ガード閾値(RuleSet から同梱 = 単一ソース)
async fn expression_seeds(State(state): State<AppState>) -> impl IntoResponse {
    Json(serde_json::json!({
        "presets": state.expressions.presets,
        "groups": state.expressions.groups,
        "links": state.expressions.links,
        "guards": {
            "max_tags": state.rules.expression_overload.max_tags,
            "incoherent_pairs": state.rules.expression_incoherent.pairs,
        },
    }))
}

/// GET /api/seeds/styles — 画風デザイナー用の静的シード + `LoRA` 合計上限(RuleSet から同梱 = 単一ソース)
async fn style_seeds(State(state): State<AppState>) -> impl IntoResponse {
    let styles = state.styles.as_ref();
    Json(serde_json::json!({
        "media": styles.media,
        "year": styles.year,
        "bands": styles.bands,
        "guards": {
            "lora_max_total": state.rules.lora_overload.max_total,
        },
    }))
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::test_support::{build_test_catalog, test_state};

    async fn get_json(path: &str) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn プリセット一覧をファイル名順で返す() {
        let (status, json) = get_json("/api/presets/models").await;
        assert_eq!(status, StatusCode::OK);
        let list = json.as_array().unwrap();
        assert_eq!(list.len(), 5);
        assert_eq!(list[0]["id"], "illustrious-xl-v01");
        assert!(
            list[0]["quality_tags"]
                .as_str()
                .unwrap()
                .contains("masterpiece")
        );
        assert_eq!(list[3]["gen_params"]["sampler"], "Euler (Karras不可)");
    }

    #[tokio::test]
    async fn 静的シードを返す() {
        let (status, json) = get_json("/api/seeds/slots").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["rating"].as_array().unwrap().len(), 4);
        assert!(
            json["subject"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "1girl")
        );
    }

    #[tokio::test]
    async fn 表情辞書をガード閾値込みで返す() {
        let (status, json) = get_json("/api/seeds/expressions").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["presets"].as_array().unwrap().len(), 26);
        assert_eq!(json["guards"]["max_tags"], 5);
        assert!(
            !json["guards"]["incoherent_pairs"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(json["groups"][0]["id"], "eyebrows");
    }

    #[tokio::test]
    async fn 画風の静的シードを返す() {
        let (status, json) = get_json("/api/seeds/styles").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["media"].as_array().unwrap().len(), 16);
        assert!(
            json["year"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "very awa")
        );
        assert_eq!(json["bands"]["strong"], 500);
        assert_eq!(json["guards"]["lora_max_total"], 1.5);
    }
}
