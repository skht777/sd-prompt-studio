//! GET /api/defaults — 軸別定番辞書の全件配信
//! - 辞書本体は静的 seeds。日本語訳と post 数のみ catalog を照会して付与する
//! - catalog 不在・照会失敗は `ja`/`post_count` なしで返す(縮退。warn ログ)

use std::collections::HashMap;

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::services::catalog::TranslationEntry;
use crate::state::AppState;

#[derive(Serialize)]
struct DefaultTagOut {
    name: String,
    ja: Option<String>,
    ja_source: Option<String>,
    post_count: Option<i64>,
}

#[derive(Serialize)]
struct DefaultGroupOut {
    label: String,
    tags: Vec<DefaultTagOut>,
}

#[derive(Serialize)]
struct AxisDefaultsOut {
    axis: String,
    groups: Vec<DefaultGroupOut>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/defaults", get(list))
}

/// 定番辞書に登場する全タグ名を集めて日本語訳と post 数を一括照会し、
/// 辞書本体(seeds)に付与して返す(starters の `list` と同じ流れ)
async fn list(State(state): State<AppState>) -> Response {
    let axes = state.defaults.all().to_vec();
    let names: Vec<String> = axes
        .iter()
        .flat_map(|a| a.groups.iter().flat_map(|g| g.tags.iter().cloned()))
        .collect();
    let catalog = state.catalog.clone();
    let query_names = names.clone();
    // 翻訳照会と post 数照会は catalog を2回 clone せず1つの spawn_blocking にまとめる
    let (translations, post_counts) = match tokio::task::spawn_blocking(move || {
        (
            catalog.lookup_translations(&names),
            catalog.lookup_post_counts(&query_names),
        )
    })
    .await
    {
        Ok((tr_result, pc_result)) => {
            let translations = tr_result.unwrap_or_else(|e| {
                tracing::warn!("defaults の翻訳照会に失敗(ja なしで縮退): {e}");
                HashMap::new()
            });
            let post_counts = pc_result.unwrap_or_else(|e| {
                tracing::warn!("defaults のpost数照会に失敗(post_count なしで縮退): {e}");
                HashMap::new()
            });
            (translations, post_counts)
        }
        Err(e) => {
            tracing::warn!("defaults の照会タスクが失敗(ja/post_count なしで縮退): {e}");
            (HashMap::new(), HashMap::new())
        }
    };
    let out: Vec<AxisDefaultsOut> = axes
        .into_iter()
        .map(|a| AxisDefaultsOut {
            axis: a.axis,
            groups: a
                .groups
                .into_iter()
                .map(|g| DefaultGroupOut {
                    label: g.label,
                    tags: g
                        .tags
                        .into_iter()
                        .map(|name| {
                            let tr: Option<&TranslationEntry> = translations.get(&name);
                            DefaultTagOut {
                                ja: tr.and_then(|t| t.ja.clone()),
                                ja_source: tr.and_then(|t| t.ja_source.clone()),
                                post_count: post_counts.get(&name).copied(),
                                name,
                            }
                        })
                        .collect(),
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

    async fn get_defaults() -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/defaults")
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
    async fn 全軸の定番を翻訳とpost数付きで返す() {
        let (status, body) = get_defaults().await;
        assert_eq!(status, StatusCode::OK);
        let list = body.as_array().unwrap();
        assert_eq!(list.len(), 7);
        // location 軸の「屋内」グループ先頭が classroom で、fixture の翻訳(教室/manual)と
        // post_count(120000)が付く
        let location = list.iter().find(|a| a["axis"] == "location").unwrap();
        let first_tag = &location["groups"][0]["tags"][0];
        assert_eq!(first_tag["name"], "classroom");
        assert_eq!(first_tag["ja"], "教室");
        assert_eq!(first_tag["ja_source"], "manual");
        assert_eq!(first_tag["post_count"], 120_000);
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
                    .uri("/api/defaults")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        // location の先頭タグ(classroom)は正常系なら「教室」が入る。縮退で ja と post_count が
        // ともに null になること
        let location = body
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["axis"] == "location")
            .unwrap()
            .clone();
        assert!(location["groups"][0]["tags"][0]["ja"].is_null());
        assert!(location["groups"][0]["tags"][0]["post_count"].is_null());
    }
}
