//! シーンの種の品質ゲート(starters spec §6/§8)
//! - 全 starter × 全モデルプリセットで compose+validate を通し、警告ゼロを確認する
//! - 種タグ合計 25 トークン以下を確認する
//!
//! 実在検証(unknown-tag)は pipeline の `validate_seeds` が正のため、ここでは vocabulary 空で
//! conflict 等の他ルールとトークン上限のみを検証する。
#![allow(non_snake_case)]

use std::collections::{HashMap, HashSet};
use std::path::Path;

use sd_prompt_studio_backend::services::catalog::TagVocabulary;
use sd_prompt_studio_backend::services::compose::{
    ComposeContext, SlotTagIn, canonicalize, serialize_board,
};
use sd_prompt_studio_backend::services::presets::{PresetRegistry, SlotSeeds};
use sd_prompt_studio_backend::services::rules::RuleSet;
use sd_prompt_studio_backend::services::starters::StarterSeeds;
use sd_prompt_studio_backend::services::styles::StyleSeeds;
use sd_prompt_studio_backend::services::tokens;
use sd_prompt_studio_backend::services::validate::{Profile, ValidateContext, validate};

fn seeds_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds")
}

#[test]
fn 全starterが全プリセットで警告ゼロで直列化できる() {
    // 実 seeds のロード方法・compose/validate の呼び順は
    // backend/tests/validate_snapshots.rs の冒頭を正として同じ形で組み立てる
    let seeds_dir = seeds_root();
    let starters = StarterSeeds::load(&seeds_dir.join("starters")).unwrap();
    let presets = PresetRegistry::load(&seeds_dir.join("models")).unwrap();
    let rules = RuleSet::load(&seeds_dir.join("rules")).unwrap();
    let slot_seeds = SlotSeeds::load(&seeds_dir.join("slots")).unwrap();
    let style_seeds = StyleSeeds::load(&seeds_dir.join("styles")).unwrap();
    // 未知タグ検証は pipeline validate_seeds が正のため、ここでは空語彙で他ルールのみ見る
    let vocabulary = TagVocabulary {
        names: HashSet::new(),
        by_popularity: Vec::new(),
    };
    let aliases: HashMap<String, String> = HashMap::new();

    for preset in presets.all() {
        for starter in starters.all() {
            let slots: HashMap<String, Vec<SlotTagIn>> = starter
                .slots
                .iter()
                .map(|(axis, tags)| {
                    (
                        axis.clone(),
                        tags.iter()
                            .map(|name| SlotTagIn {
                                name: name.clone(),
                                weight: None,
                            })
                            .collect(),
                    )
                })
                .collect();

            // canonicalize → serialize_board → validate(routers/compose.rs:68-95 と同順)
            let ctx = ComposeContext {
                preset,
                aliases: &aliases,
            };
            let board = canonicalize(&slots, &ctx).unwrap();
            let output = serialize_board(&board, &ctx);
            let warnings = validate(
                &board,
                &output,
                &ValidateContext {
                    preset,
                    rules: &rules,
                    vocabulary: &vocabulary,
                    seeds: &slot_seeds,
                    styles: &style_seeds,
                    profile: Profile::A1111,
                    loras: &[],
                },
            );
            assert!(
                warnings.is_empty(),
                "{}/{}: {warnings:?}",
                preset.id,
                starter.id
            );
        }
    }
}

#[test]
fn 全starterの種タグ合計は25トークン以下() {
    let starters = StarterSeeds::load(&seeds_root().join("starters")).unwrap();
    for starter in starters.all() {
        let tags: Vec<String> = starter.slots.values().flatten().cloned().collect();
        let n = tokens::count(&tags.join(", "));
        assert!(n <= 25, "{}: {n} トークン", starter.id);
    }
}
