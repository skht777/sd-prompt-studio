//! タグ検索・詳細 API

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::services::catalog::CatalogError;
use crate::state::AppState;

const DEFAULT_LIMIT: u32 = 50;
const MAX_LIMIT: u32 = 200;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tags/search", get(search))
        .route("/tags/{name}", get(detail))
}

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    q: String,
    axis: Option<String>,
    limit: Option<u32>,
}

/// GET /api/tags/search?q=&axis=&limit=
async fn search(State(state): State<AppState>, Query(p): Query<SearchParams>) -> Response {
    let limit = p.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    let catalog = state.catalog.clone();
    let result =
        tokio::task::spawn_blocking(move || catalog.search(&p.q, p.axis.as_deref(), limit)).await;
    match result {
        Ok(Ok(hits)) => Json(hits).into_response(),
        Ok(Err(CatalogError::UnknownAxis(axis))) => error_response(
            StatusCode::BAD_REQUEST,
            "unknown-axis",
            &format!("不明な軸フィルタ: {axis}"),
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

/// GET /api/tags/{name}
async fn detail(State(state): State<AppState>, Path(name): Path<String>) -> Response {
    let catalog = state.catalog.clone();
    match tokio::task::spawn_blocking(move || catalog.tag_detail(&name)).await {
        Ok(Ok(Some(d))) => Json(d).into_response(),
        Ok(Ok(None)) => error_response(
            StatusCode::NOT_FOUND,
            "tag-not-found",
            "タグが見つかりません",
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

/// 共通エラーモデル {"error", "code"}(spec-architecture)
fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({ "error": message, "code": code })),
    )
        .into_response()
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

    async fn get_json(path: &str) -> (StatusCode, serde_json::Value) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(AppState {
            catalog: Catalog::new(&cat.path),
        });
        let res = app
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let body = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn 検索APIがヒットをJSONで返す() {
        let (status, json) =
            get_json("/api/tags/search?q=%E3%81%9B%E3%81%84%E3%81%B5%E3%81%8F").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json[0]["name"], "school uniform");
        assert_eq!(json[0]["matched_via"], "alias");
    }

    #[tokio::test]
    async fn 空クエリは空配列を返す() {
        let (status, json) = get_json("/api/tags/search?q=").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json.as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn 不明な軸フィルタは400を返す() {
        let (status, json) = get_json("/api/tags/search?q=smile&axis=quality").await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-axis");
    }

    #[tokio::test]
    async fn limitは上限200に丸められる() {
        // 上限超の指定でもエラーにならず 200 で返る(丸め自体は結果件数では観測できないため�soup通のみ)
        let (status, _) = get_json("/api/tags/search?q=uniform&limit=10000").await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn タグ詳細APIが404とtag_not_foundを返す() {
        let (status, json) = get_json("/api/tags/no%20such%20tag").await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(json["code"], "tag-not-found");
    }

    #[tokio::test]
    async fn タグ詳細APIがエイリアス込みで返す() {
        let (status, json) = get_json("/api/tags/school%20uniform").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["aliases"][0], "seifuku");
    }
}
