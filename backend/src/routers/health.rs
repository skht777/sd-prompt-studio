//! ヘルスチェック: /api/health (liveness) と /api/ready (readiness)

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::state::AppState;

#[derive(Serialize)]
struct Health {
    status: &'static str,
    version: &'static str,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// readiness: catalog.sqlite を実際に開けるかを確認する
async fn ready(State(state): State<AppState>) -> Response {
    let catalog = state.catalog.clone();
    let ok = tokio::task::spawn_blocking(move || catalog.open().is_ok())
        .await
        .unwrap_or(false);
    if ok {
        Json(Health {
            status: "ok",
            version: env!("CARGO_PKG_VERSION"),
        })
        .into_response()
    } else {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(Health {
                status: "catalog_unavailable",
                version: env!("CARGO_PKG_VERSION"),
            }),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use rstest::rstest;
    use tower::ServiceExt;

    use crate::services::catalog::Catalog;
    use crate::test_support::{build_test_catalog, test_state};

    #[rstest]
    #[case::health("/api/health")]
    #[case::ready("/api/ready")]
    #[tokio::test]
    async fn ヘルスチェックがokを返す(#[case] path: &str) {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));

        let res = app
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], "ok");
    }

    #[tokio::test]
    async fn カタログが無いときreadyは503を返す() {
        // presets/slot_seeds は実 seeds を流用し、catalog のみ不在パスに差し替える
        let mut state = test_state(&build_test_catalog());
        state.catalog = Catalog::new("/no/such/catalog.sqlite");
        let app = crate::bootstrap::build_app(state);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/ready")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
