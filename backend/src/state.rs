//! アプリケーション全体で共有する状態

use std::collections::HashMap;
use std::sync::Arc;

use crate::services::catalog::{Catalog, TagVocabulary};
use crate::services::expressions::ExpressionSeeds;
use crate::services::presets::{PresetRegistry, SlotSeeds};
use crate::services::rules::RuleSet;
use crate::services::starters::StarterSeeds;
use crate::services::styles::StyleSeeds;
use crate::services::templates::TemplateSeeds;
use crate::services::user_db::UserDb;

/// 起動時にロードした読み取り専用データの共有(M2 設計: 起動時ロード方式)
#[derive(Clone)]
pub struct AppState {
    pub catalog: Catalog,
    pub presets: Arc<PresetRegistry>,
    pub slot_seeds: Arc<SlotSeeds>,
    /// 表情辞書(seeds/expressions/*.yaml。表情デザイナー用の配信 API が参照する)
    pub expressions: Arc<ExpressionSeeds>,
    /// 画風の静的シード(seeds/styles/*.yaml。画風デザイナー用の配信 API + unknown-tag 免除が参照する)
    pub styles: Arc<StyleSeeds>,
    /// シーンの種(seeds/starters/presets.yaml。ビルダー着手前のカード配信 API が参照する)
    pub starters: Arc<StarterSeeds>,
    /// 軸別定番辞書(seeds/defaults/*.yaml。ブラウズのピン留めと空スロット縮退が参照する)
    pub defaults: Arc<crate::services::defaults::DefaultSeeds>,
    /// 同梱テンプレート(seeds/templates/*.yaml。テンプレ配信 API が参照する)
    pub templates: Arc<TemplateSeeds>,
    /// aliases 全対(antecedent → consequent)。catalog 不在時は空マップで縮退
    pub aliases: Arc<HashMap<String, String>>,
    /// catalog の全タグ語彙(unknown-tag 判定用)。catalog 不在時は空で縮退
    pub vocabulary: Arc<TagVocabulary>,
    /// 検証ルール辞書(seeds/rules/*.yaml。起動時ロード、欠落・不正は起動エラー)
    pub rules: Arc<RuleSet>,
    /// user.sqlite への接続ファクトリ(レシピ等のユーザーデータ。書き込みはここのみ)
    pub user_db: UserDb,
}
