//! GET /api/templates — 同梱テンプレートの全件配信
//! - テンプレ本体は静的 seeds。日本語訳のみ catalog(translations)を照会して付与する
//! - catalog 不在・照会失敗は ja なしで返す(縮退。warn ログ)

use std::collections::HashMap;

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::services::catalog::TranslationEntry;
use crate::state::AppState;

#[derive(Serialize)]
struct TemplateTagOut {
    name: String,
    ja: Option<String>,
    ja_source: Option<String>,
}

#[derive(Serialize)]
struct TemplateOut {
    id: String,
    label: String,
    description: String,
    target_preset: String,
    slots: std::collections::BTreeMap<String, Vec<TemplateTagOut>>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/templates", get(list))
}

/// テンプレに登場する全タグ名を集めて日本語訳を一括照会し、テンプレ本体に付与して返す
/// (starters の `list` と同じ流れ)
async fn list(State(state): State<AppState>) -> Response {
    let templates = state.templates.all().to_vec();
    let names: Vec<String> = templates
        .iter()
        .flat_map(|t| t.slots.values().flatten().cloned())
        .collect();
    let catalog = state.catalog.clone();
    let translations: HashMap<String, TranslationEntry> =
        match tokio::task::spawn_blocking(move || catalog.lookup_translations(&names)).await {
            Ok(Ok(map)) => map,
            Ok(Err(e)) => {
                tracing::warn!("templates の翻訳照会に失敗(ja なしで縮退): {e}");
                HashMap::new()
            }
            Err(e) => {
                tracing::warn!("templates の翻訳照会タスクが失敗(ja なしで縮退): {e}");
                HashMap::new()
            }
        };
    let out: Vec<TemplateOut> = templates
        .into_iter()
        .map(|t| TemplateOut {
            id: t.id,
            label: t.label,
            description: t.description,
            target_preset: t.target_preset,
            slots: t
                .slots
                .into_iter()
                .map(|(axis, tags)| {
                    let tags = tags
                        .into_iter()
                        .map(|name| {
                            let tr = translations.get(&name);
                            TemplateTagOut {
                                ja: tr.and_then(|t| t.ja.clone()),
                                ja_source: tr.and_then(|t| t.ja_source.clone()),
                                name,
                            }
                        })
                        .collect();
                    (axis, tags)
                })
                .collect(),
        })
        .collect();
    Json(out).into_response()
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use crate::test_support::{build_test_catalog, test_state};

    async fn get_templates() -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/templates")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn 全テンプレを翻訳付きで返す() {
        let (status, body) = get_templates().await;
        assert_eq!(status, StatusCode::OK);
        let list = body.as_array().unwrap();
        assert_eq!(list.len(), 7);
        let t = list.iter().find(|t| t["id"] == "seifuku-noobai").unwrap();
        assert_eq!(t["target_preset"], "noobai-xl-vpred");
        // fixture 翻訳の陽性検証(classroom=教室/manual)
        let location = t["slots"]["location"].as_array().unwrap();
        assert_eq!(location[0]["name"], "classroom");
        assert_eq!(location[0]["ja"], "教室");
    }

    #[tokio::test]
    async fn catalogが無くてもjaなしで返す() {
        let cat = build_test_catalog();
        let mut state = test_state(&cat);
        state.catalog = crate::services::catalog::Catalog::new(std::path::PathBuf::from(
            "/nonexistent/catalog.sqlite",
        ));
        let app = crate::bootstrap::build_app(state);
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/templates")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let t = body
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == "seifuku-noobai")
            .unwrap()
            .clone();
        assert!(t["slots"]["location"][0]["ja"].is_null());
    }
}
