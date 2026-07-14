//! GET /api/starters — シーンの種の全件配信
//! - 種本体は静的 seeds。日本語訳のみ catalog(translations)を照会して付与する
//! - catalog 不在・照会失敗は ja なしで返す(縮退。warn ログ)

use std::collections::{BTreeMap, HashMap};

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::services::catalog::TranslationEntry;
use crate::state::AppState;

#[derive(Serialize)]
struct StarterTagOut {
    name: String,
    ja: Option<String>,
    ja_source: Option<String>,
}

#[derive(Serialize)]
struct StarterOut {
    id: String,
    label: String,
    icon: String,
    cluster: String,
    slots: BTreeMap<String, Vec<StarterTagOut>>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/starters", get(list))
}

/// 種に登場する全タグ名を集めて日本語訳を一括照会し、種本体に付与して返す
async fn list(State(state): State<AppState>) -> Response {
    let starters = state.starters.all().to_vec();
    let names: Vec<String> = starters
        .iter()
        .flat_map(|s| s.slots.values().flatten().cloned())
        .collect();
    let catalog = state.catalog.clone();
    let translations: HashMap<String, TranslationEntry> =
        match tokio::task::spawn_blocking(move || catalog.lookup_translations(&names)).await {
            Ok(Ok(map)) => map,
            Ok(Err(e)) => {
                tracing::warn!("starters の翻訳照会に失敗(ja なしで縮退): {e}");
                HashMap::new()
            }
            Err(e) => {
                tracing::warn!("starters の翻訳照会タスクが失敗(ja なしで縮退): {e}");
                HashMap::new()
            }
        };
    let out: Vec<StarterOut> = starters
        .into_iter()
        .map(|s| StarterOut {
            id: s.id,
            label: s.label,
            icon: s.icon,
            cluster: s.cluster,
            slots: s
                .slots
                .into_iter()
                .map(|(axis, tags)| {
                    let tags = tags
                        .into_iter()
                        .map(|name| {
                            let tr = translations.get(&name);
                            StarterTagOut {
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

    async fn get_starters() -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/starters")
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
    async fn 全件をカード表示に必要な形で返す() {
        let (status, body) = get_starters().await;
        assert_eq!(status, StatusCode::OK);
        let list = body.as_array().unwrap();
        assert_eq!(list.len(), 27);
        let first = &list[0];
        assert_eq!(first["id"], "quiet-afterschool");
        assert_eq!(first["cluster"], "indoor-calm");
        // slots は {axis: [{name, ja, ja_source}]} 形式。
        // 翻訳付与の配線を陽性検証する(fixture: classroom=教室/manual、sunset=夕焼け/machine)
        let location = first["slots"]["location"].as_array().unwrap();
        assert_eq!(location[0]["name"], "classroom");
        assert_eq!(location[0]["ja"], "教室");
        assert_eq!(location[0]["ja_source"], "manual");
        let time_weather = first["slots"]["time_weather"].as_array().unwrap();
        assert_eq!(time_weather[0]["name"], "sunset");
        assert_eq!(time_weather[0]["ja"], "夕焼け");
        assert_eq!(time_weather[0]["ja_source"], "machine");
        // 訳なしタグは ja が null(キー自体は出す — TagHit と同じ)
        let subject = first["slots"]["subject"].as_array().unwrap();
        assert_eq!(subject[0]["name"], "1girl");
        assert!(subject[0].get("ja").is_some());
        assert!(subject[0]["ja"].is_null());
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
                    .uri("/api/starters")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        // location[0](classroom)は正常系なら「教室」が入る軸。catalog 不在の縮退で
        // ja が確実に null(=翻訳照会がスキップされた)ことを検証する
        // (subject[0]=1girl は正常系でも訳なしのため、縮退の有無を判別できない)
        assert!(body[0]["slots"]["location"][0]["ja"].is_null());
    }
}
