//! 共起サジェスト API(m4-design §2)
//! - tags / axis は必須。catalog 不在・共起空は空配列で縮退(warn ログ)

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::catalog::CatalogError;
use crate::services::tag_text;
use crate::state::AppState;

const DEFAULT_LIMIT: u32 = 10;
const MAX_LIMIT: u32 = 50;
/// 入力タグ数の上限(SQLite の変数上限対策 — 超過分は切り詰める)
const MAX_INPUT_TAGS: usize = 100;

pub fn router() -> Router<AppState> {
    Router::new().route("/suggest", get(suggest))
}

#[derive(Deserialize)]
struct SuggestParams {
    tags: Option<String>,
    axis: Option<String>,
    limit: Option<u32>,
}

/// GET /api/suggest?tags=a,b&axis=&limit=
async fn suggest(State(state): State<AppState>, Query(p): Query<SuggestParams>) -> Response {
    // 入力タグはエイリアス正準化を通す(§2。空なら 400 — 無条件人気は提案しない)
    let tags: Vec<String> = p
        .tags
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(MAX_INPUT_TAGS)
        .map(|s| tag_text::canonical_name(s, &state.aliases))
        .collect();
    if tags.is_empty() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "missing-tags",
            "tags は必須です(ボードの選択タグをカンマ区切りで指定)",
        );
    }
    let Some(axis) = p.axis.filter(|a| !a.is_empty()) else {
        return error_response(StatusCode::BAD_REQUEST, "missing-axis", "axis は必須です");
    };
    let limit = p.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    let catalog = state.catalog.clone();
    let result = tokio::task::spawn_blocking(move || catalog.suggest(&tags, &axis, limit)).await;
    match result {
        Ok(Ok(hits)) => Json(hits).into_response(),
        Ok(Err(CatalogError::UnknownAxis(axis))) => error_response(
            StatusCode::BAD_REQUEST,
            "unknown-axis",
            &format!("不明な軸フィルタ: {axis}"),
        ),
        // catalog 不在は空配列で縮退(starters と同方針 — suggest はビルダーの補助機能)
        Ok(Err(CatalogError::Open(e))) => {
            tracing::warn!("suggest の catalog 照会に失敗(空配列で縮退): {e}");
            Json(Vec::<crate::services::suggest::SuggestHit>::new()).into_response()
        }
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

    async fn get_json(path: &str) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn 候補をランキング順にJSONで返す() {
        let (status, json) = get_json("/api/suggest?tags=1girl,classroom&axis=attire").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json[0]["name"], "serafuku");
        assert_eq!(json[0]["matched"], 2);
        // ja_source が API 契約に含まれる(翻訳品質階層の表示用)
        assert!(json[0].get("ja_source").is_some());
    }

    #[tokio::test]
    async fn 入力タグはエイリアス正準化される() {
        // seifuku → school uniform(共起の tag_a)へ名寄せされ location 候補が返る
        let (status, json) = get_json("/api/suggest?tags=seifuku&axis=location").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json[0]["name"], "classroom");
    }

    #[tokio::test]
    async fn tagsが空なら400のmissing_tags() {
        let (status, json) = get_json("/api/suggest?tags=&axis=attire").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "missing-tags");
    }

    #[tokio::test]
    async fn axisが無ければ400のmissing_axis() {
        let (status, json) = get_json("/api/suggest?tags=1girl").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "missing-axis");
    }

    #[tokio::test]
    async fn 受理外の軸は400のunknown_axis() {
        let (status, json) = get_json("/api/suggest?tags=1girl&axis=subject").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-axis");
    }

    #[tokio::test]
    async fn limitで件数が制限される() {
        // attire 候補は 3 件(school uniform / serafuku / pleated skirt)→ limit=2 で 2 件
        let (status, json) = get_json("/api/suggest?tags=1girl&axis=attire&limit=2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json.as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn 共起の無い入力タグは空配列を返す() {
        // long hair は共起フィクスチャに tag_a として存在しない → 200 の空配列(通常動作)
        let (status, json) = get_json("/api/suggest?tags=long%20hair&axis=attire").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json.as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn 入力タグは100個で切り詰められる() {
        // 先頭 100 個は共起を持たないダミー、101 個目に共起を持つ 1girl。
        // MAX_INPUT_TAGS の切り詰めにより 1girl は捨てられ、候補は空になる
        let dummies: Vec<String> = (0..100).map(|i| format!("dummy{i}")).collect();
        let tags = format!("{},1girl", dummies.join(","));
        let (status, json) = get_json(&format!("/api/suggest?tags={tags}&axis=attire")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json.as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn catalogが無ければ空配列で縮退する() {
        let cat = build_test_catalog();
        let mut state = test_state(&cat);
        state.catalog = crate::services::catalog::Catalog::new(std::path::PathBuf::from(
            "/nonexistent/catalog.sqlite",
        ));
        let app = crate::bootstrap::build_app(state);
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/suggest?tags=1girl&axis=attire")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body.as_array().unwrap().len(), 0);
    }
}
