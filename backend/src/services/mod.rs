//! ビジネスロジック層 (文法エンジン / 検証エンジン / カタログ照会)
//!
//! M2b 以降でモジュールを追加する: recipes

pub mod catalog;
pub mod compose;
pub mod decompose;
pub mod presets;
pub mod query_norm;
pub mod rules;
pub mod tag_text;
pub mod tokens;
pub mod validate;
