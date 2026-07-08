//! 代表「問題ボード」の警告リストを insta で固定する(M2b `DoD` の統合面)。
//! 実 seeds/rules × 実プリセット(illustrious-xl-v01)× 実 compose 出力で
//! validate の出力全体(ルール・severity・message・targets・fix)の回帰を防ぐ。

#![allow(non_snake_case)]

use std::collections::HashMap;
use std::path::Path;

use sd_prompt_studio_backend::services::catalog::TagVocabulary;
use sd_prompt_studio_backend::services::compose::{
    ComposeContext, SlotTagIn, canonicalize, serialize_board,
};
use sd_prompt_studio_backend::services::presets::{PresetRegistry, SlotSeeds};
use sd_prompt_studio_backend::services::rules::RuleSet;
use sd_prompt_studio_backend::services::styles::StyleSeeds;
use sd_prompt_studio_backend::services::validate::{Profile, ValidateContext, validate};

fn tag(name: &str, weight: Option<f64>) -> SlotTagIn {
    SlotTagIn {
        name: name.to_string(),
        weight,
    }
}

#[test]
fn 代表問題ボードの警告スナップショット() {
    let seeds_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds");
    let registry = PresetRegistry::load(&seeds_dir.join("models")).unwrap();
    let preset = registry.get("illustrious-xl-v01").unwrap();
    let rules = RuleSet::load(&seeds_dir.join("rules")).unwrap();
    let slot_seeds = SlotSeeds::load(&seeds_dir.join("slots")).unwrap();
    let style_seeds = StyleSeeds::load(&seeds_dir.join("styles")).unwrap();
    // 語彙は固定リスト(実カタログ非依存でテストを決定論化)
    let names = ["smile", "light smile", "day", "night", "1girl", "blurry"];
    let vocabulary = TagVocabulary {
        names: names.iter().map(ToString::to_string).collect(),
        by_popularity: names.iter().map(ToString::to_string).collect(),
    };
    let aliases: HashMap<String, String> = HashMap::new();

    // 問題ボード: 方言(score_9)・矛盾(day+night)・語包含(smile⊂light smile)・
    // 否定形(without humans)・品質手動(masterpiece)・重み超過(1.8)・未知タグ
    let slots = HashMap::from([
        ("subject".to_string(), vec![tag("1girl", None)]),
        (
            "expression".to_string(),
            vec![tag("smile", Some(1.8)), tag("light smile", None)],
        ),
        ("style".to_string(), vec![tag("score_9", None)]),
        (
            "time_weather".to_string(),
            vec![tag("day", None), tag("night", None)],
        ),
        (
            "other".to_string(),
            vec![tag("without humans", None), tag("masterpiece", None)],
        ),
        ("negative".to_string(), vec![tag("blurry", Some(2.0))]),
    ]);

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
    insta::assert_json_snapshot!("problem-board-warnings", warnings);
}
