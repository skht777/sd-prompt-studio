//! レシピ API(user.sqlite への CRUD。M2 設計 §8)

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::routers::support::error_response;
use crate::services::recipes::{self, RecipeError, RecipeInput};
use crate::services::user_db::UserDb;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/recipes", post(create).get(list))
        .route("/recipes/{id}", get(get_one).put(update).delete(remove))
        .route("/recipes/{id}/duplicate", post(duplicate))
}

/// rusqlite は同期のため `spawn_blocking` で実行し、結果を JSON へ変換する共通ヘルパ
async fn run_blocking<T, F>(user_db: UserDb, f: F) -> Response
where
    T: serde::Serialize + Send + 'static,
    F: FnOnce(&rusqlite::Connection) -> Result<T, RecipeError> + Send + 'static,
{
    let result = tokio::task::spawn_blocking(move || {
        let conn = user_db.open()?;
        f(&conn)
    })
    .await;
    match result {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => recipe_error(&e),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "recipe-error",
            &e.to_string(),
        ),
    }
}

fn recipe_error(e: &RecipeError) -> Response {
    match e {
        RecipeError::NotFound(_) => {
            error_response(StatusCode::NOT_FOUND, "recipe-not-found", &e.to_string())
        }
        RecipeError::EmptyName | RecipeError::UnknownSlot(_) => {
            error_response(StatusCode::BAD_REQUEST, "invalid-recipe", &e.to_string())
        }
        _ => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "recipe-error",
            &e.to_string(),
        ),
    }
}

async fn create(State(state): State<AppState>, Json(input): Json<RecipeInput>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        recipes::create(conn, &input)
    })
    .await
}

async fn list(State(state): State<AppState>) -> Response {
    run_blocking(state.user_db.clone(), recipes::list).await
}

async fn get_one(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| recipes::get(conn, id)).await
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<RecipeInput>,
) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        recipes::update(conn, id, &input)
    })
    .await
}

async fn duplicate(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    run_blocking(state.user_db.clone(), move |conn| {
        recipes::duplicate(conn, id)
    })
    .await
}

/// DELETE は成功時 204(ボディなし)のため `run_blocking` を使わない
async fn remove(State(state): State<AppState>, Path(id): Path<i64>) -> Response {
    let user_db = state.user_db.clone();
    let result = tokio::task::spawn_blocking(move || {
        let conn = user_db.open()?;
        recipes::delete(&conn, id)
    })
    .await;
    match result {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => recipe_error(&e),
        Err(e) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "recipe-error",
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

    /// 1つの app(= 1つの user.sqlite)に対して複数リクエストを送るヘルパ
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

    fn recipe_body(name: &str) -> serde_json::Value {
        serde_json::json!({
            "name": name,
            "model": "noobai-xl-vpred",
            "memo": "テスト",
            "slots": {"expression": [{"name": "smile", "weight": 0.8}]}
        })
    }

    #[tokio::test]
    async fn レシピのCRUDと複製が一連で動く() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));

        // 保存
        let (status, saved) =
            send(&app, "POST", "/api/recipes", Some(recipe_body("学園もの"))).await;
        assert_eq!(status, StatusCode::OK);
        let id = saved["id"].as_i64().unwrap();
        assert_eq!(saved["name"], "学園もの");
        assert_eq!(saved["slots"]["expression"][0]["name"], "smile");

        // 一覧
        let (status, listed) = send(&app, "GET", "/api/recipes", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed.as_array().unwrap().len(), 1);

        // 取得
        let (status, got) = send(&app, "GET", &format!("/api/recipes/{id}"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(got["memo"], "テスト");

        // 上書き
        let (status, updated) = send(
            &app,
            "PUT",
            &format!("/api/recipes/{id}"),
            Some(recipe_body("学園もの v2")),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(updated["name"], "学園もの v2");

        // 複製
        let (status, copy) =
            send(&app, "POST", &format!("/api/recipes/{id}/duplicate"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(copy["name"], "学園もの v2 (コピー)");

        // 削除 → 404
        let (status, _) = send(&app, "DELETE", &format!("/api/recipes/{id}"), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, err) = send(&app, "GET", &format!("/api/recipes/{id}"), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(err["code"], "recipe-not-found");
    }

    #[tokio::test]
    async fn loras付きで保存すると取得時に復元される() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));

        let mut body = recipe_body("LoRA付き");
        body["loras"] = serde_json::json!([
            {"name": "my_lora", "model_weight": 0.8, "clip_weight": 0.7}
        ]);
        let (status, saved) = send(&app, "POST", "/api/recipes", Some(body)).await;
        assert_eq!(status, StatusCode::OK);
        let id = saved["id"].as_i64().unwrap();

        let (status, got) = send(&app, "GET", &format!("/api/recipes/{id}"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(got["loras"][0]["name"], "my_lora");
    }

    #[tokio::test]
    async fn 空の名前は400を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let (status, err) = send(&app, "POST", "/api/recipes", Some(recipe_body("  "))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(err["code"], "invalid-recipe");
    }

    #[tokio::test]
    async fn 未知のスロット軸を含むレシピは400を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let mut body = recipe_body("x");
        body["slots"] = serde_json::json!({"bogus": [{"name": "y"}]});
        let (status, err) = send(&app, "POST", "/api/recipes", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(err["code"], "invalid-recipe");
    }

    #[tokio::test]
    async fn 存在しないidは404を返す() {
        let cat = build_test_catalog();
        let app = crate::bootstrap::build_app(test_state(&cat));
        let (status, err) = send(&app, "PUT", "/api/recipes/999", Some(recipe_body("x"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(err["code"], "recipe-not-found");
    }
}
