//! アプリ全体で共有する状態

use crate::services::catalog::Catalog;

#[derive(Clone)]
pub struct AppState {
    pub catalog: Catalog,
}
