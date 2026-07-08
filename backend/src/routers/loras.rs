//! `LoRA` 登録 API(user.sqlite への CRUD。M3b 設計 §7)

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::routers::support::error_response;
use crate::services::loras::{self, LoraError, LoraInput};
use crate::services::user_db::UserDb;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/loras", post(create).get(list))
        .route("/loras/{id}", get(get_one).put(update).delete(remove))
}

/// rusqlite は同期のため `spawn_blocking` で実行し、結果を JSON へ変換する共通ヘルパ
/// (recipes ルーターと同型)
async fn run_blocking<T, F>(user_db: UserDb, f: F) -> Response
where
    T: serde::Serialize + Send + 'static,
    F: FnOnce(&rusqlite::Connection) -> Result<T, LoraError> + Send + 'static,
{
    let result = tokio::task::spawn_blocking(move || {
        let conn = user_db.open()?;
        f(&conn)
    })
    .await;
    match result {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => lora_error(&e),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "lora-error",
            &e.to_string(),
        ),
    }
}

fn lora_error(e: &LoraError) -> Response {
    match e {
        LoraError::NotFound(_) => {
            error_response(StatusCode::NOT_FOUND, "lora-not-found", &e.to_string())
        }
        LoraError::EmptyName | LoraError::InvalidName(_) => {
            error_response(StatusCode::BAD_REQUEST, "invalid-lora", &e.to_string())
        }
        _ => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "lora-error",
            &e.to_string(),
        ),
    }
}

async fn create(State(state): State<AppState>, Json(input): Json<LoraInput>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        loras::create(conn, &input)
    })
    .await
}

async fn list(State(state): State<AppState>) -> Response {
    run_blocking(state.user_db.clone(), loras::list).await
}

async fn get_one(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| loras::get(conn, id)).await
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<LoraInput>,
) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        loras::update(conn, id, &input)
    })
    .await
}

/// DELETE は成功時 204(ボディなし)のため `run_blocking` を使わない
async fn remove(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    let user_db = state.user_db.clone();
    let result = tokio::task::spawn_blocking(move || {
        let conn = user_db.open()?;
        loras::delete(&conn, id)
    })
    .await;
    match result {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => lora_error(&e),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "lora-error",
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

    /// 1つの app(= 1つの user.sqlite)に対して複数リクエストを送るヘルパ(recipes ルーターと同型)
    async fn send(
        app: &axum::Router,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, serde_json::Value) {
        let mut builder = Request::builder().method(method).uri(path);
        let request = match body {
            Some(json) => {
                builder = builder.header("content-type", "application/json");
                builder.body(Body::from(json.to_string())).unwrap()
            }
            None => builder.body(Body::empty()).unwrap(),
        };
        let res = app.clone().oneshot(request).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = if bytes.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, json)
    }

    fn lora_body(name: &str) -> serde_json::Value {
        serde_json::json!({
            "name": name,
            "trigger_words": "trigger1, trigger2",
            "model_weight": 0.8,
            "clip_weight": 0.7,
            "memo": "テスト"
        })
    }

    #[tokio::test]
    async fn LoRAのCRUDが一連で動く() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));

        // 登録
        let (status, saved) = send(&app, "POST", "/api/loras", Some(lora_body("my_lora"))).await;
        assert_eq!(status, StatusCode::OK);
        let id = saved["id"].as_i64().unwrap();
        assert_eq!(saved["name"], "my_lora");
        assert_eq!(saved["model_weight"], 0.8);

        // 一覧
        let (status, listed) = send(&app, "GET", "/api/loras", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed.as_array().unwrap().len(), 1);

        // 取得
        let (status, got) = send(&app, "GET", &format!("/api/loras/{id}"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(got["memo"], "テスト");

        // 更新
        let (status, updated) = send(
            &app,
            "PUT",
            &format!("/api/loras/{id}"),
            Some(lora_body("my_lora_v2")),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(updated["name"], "my_lora_v2");

        // 削除 → 404
        let (status, _) = send(&app, "DELETE", &format!("/api/loras/{id}"), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, err) = send(&app, "GET", &format!("/api/loras/{id}"), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(err["code"], "lora-not-found");
    }

    #[tokio::test]
    async fn 空の名前は400を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let (status, err) = send(&app, "POST", "/api/loras", Some(lora_body("  "))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(err["code"], "invalid-lora");
    }

    #[tokio::test]
    async fn 禁止文字を含む名前は400を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let (status, err) = send(&app, "POST", "/api/loras", Some(lora_body("a:b"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(err["code"], "invalid-lora");
    }

    #[tokio::test]
    async fn 存在しないidは404を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let (status, err) = send(&app, "PUT", "/api/loras/999", Some(lora_body("x"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(err["code"], "lora-not-found");
    }
}
