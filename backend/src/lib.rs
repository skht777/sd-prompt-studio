//! sd-prompt-studio backend
//!
//! レイヤー規約: `routers → services → 外部クレート/std`
//! - routers: HTTP ハンドラ。services 経由でのみデータへアクセスする
//! - services: 文法エンジン・検証エンジン・カタログ照会などの純粋ロジック

pub mod bootstrap;
pub mod routers;
pub mod services;
pub mod state;

#[cfg(test)]
pub(crate) mod test_support;
