//! タググループ API(ブラウズモード用)

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;

use crate::routers::support::error_response;
use crate::services::catalog::CatalogError;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/groups", get(list))
        .route("/groups/{slug}/tags", get(members))
}

#[derive(Deserialize)]
struct ListParams {
    axis: Option<String>,
}

/// GET /api/groups?axis=  — グループツリー(axis 省略時は全軸)
async fn list(State(state): State<AppState>, Query(p): Query<ListParams>) -> Response {
    let catalog = state.catalog.clone();
    let result = tokio::task::spawn_blocking(move || catalog.list_groups(p.axis.as_deref())).await;
    match result {
        Ok(Ok(tree)) => Json(tree).into_response(),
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

/// GET /api/groups/{slug}/tags — グループの直下メンバー(post 数降順)
async fn members(State(state): State<AppState>, Path(slug): Path<String>) -> Response {
    let catalog = state.catalog.clone();
    match tokio::task::spawn_blocking(move || catalog.group_members(&slug)).await {
        Ok(Ok(Some(hits))) => Json(hits).into_response(),
        Ok(Ok(None)) => error_response(
            StatusCode::NOT_FOUND,
            "group-not-found",
            "グループが見つかりません",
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

    use crate::test_support::{build_test_catalog, build_test_catalog_v1, test_state};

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
    async fn グループツリーAPIが軸フィルタ付きで返す() {
        let (status, json) = get_json("/api/groups?axis=attire").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json[0]["slug"], "attire-top");
        assert_eq!(json[0]["children"][0]["slug"], "attire-top--uniforms");
        assert_eq!(json[0]["children"][0]["tag_count"], 2);
    }

    #[tokio::test]
    async fn グループの不明な軸フィルタは400を返す() {
        let (status, json) = get_json("/api/groups?axis=quality").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["code"], "unknown-axis");
    }

    #[tokio::test]
    async fn グループメンバーAPIがTagHitで返す() {
        let (status, json) = get_json("/api/groups/attire-top--uniforms/tags").await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(json[0]["name"], "school uniform");
        assert_eq!(json[0]["matched_via"], "group");
    }

    #[tokio::test]
    async fn 存在しないグループは404を返す() {
        let (status, json) = get_json("/api/groups/no-such/tags").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(json["code"], "group-not-found");
    }

    #[tokio::test]
    async fn タグ詳細に所属グループが含まれる() {
        let (status, json) = get_json("/api/tags/school%20uniform").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["groups"][0]["slug"], "attire-top--uniforms");
        assert_eq!(json["groups"][0]["label"], "制服");
    }

    #[tokio::test]
    async fn 旧カタログではグループAPIが空配列で縮退する() {
        let cat = build_test_catalog_v1();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/groups")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json.as_array().unwrap().len(), 0);
    }
}
