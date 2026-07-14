//! アプリケーションの組み立て (router / middleware / 静的ファイル)

use axum::Router;
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

use crate::state::AppState;

/// API ルーター + 静的ファイル配信を組み立てる
pub fn build_app(state: AppState) -> Router {
    let api = Router::new()
        .merge(crate::routers::compose::router())
        .merge(crate::routers::decompose::router())
        .merge(crate::routers::defaults::router())
        .merge(crate::routers::export::router())
        .merge(crate::routers::groups::router())
        .merge(crate::routers::health::router())
        .merge(crate::routers::loras::router())
        .merge(crate::routers::presets::router())
        .merge(crate::routers::recipes::router())
        .merge(crate::routers::starters::router())
        .merge(crate::routers::suggest::router())
        .merge(crate::routers::tags::router())
        .merge(crate::routers::templates::router())
        .with_state(state);

    let mut app = Router::new().nest("/api", api);

    // Docker 配布時はフロントエンドのビルド成果物を同居配信する (開発時は Vite が別ポートで担う)
    let static_dir = std::env::var("STATIC_DIR").unwrap_or_else(|_| "static".into());
    if std::path::Path::new(&static_dir).is_dir() {
        app = app.fallback_service(tower_http::services::ServeDir::new(static_dir));
    }

    app.layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
}
