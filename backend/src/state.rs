//! アプリケーション全体で共有する状態

use std::collections::HashMap;
use std::sync::Arc;

use crate::services::catalog::Catalog;
use crate::services::presets::{PresetRegistry, SlotSeeds};

/// 起動時にロードした読み取り専用データの共有(M2 設計: 起動時ロード方式)
#[derive(Clone)]
pub struct AppState {
    pub catalog: Catalog,
    pub presets: Arc<PresetRegistry>,
    pub slot_seeds: Arc<SlotSeeds>,
    /// aliases 全対(antecedent → consequent)。catalog 不在時は空マップで縮退
    pub aliases: Arc<HashMap<String, String>>,
}
