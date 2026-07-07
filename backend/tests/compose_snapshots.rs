//! `DoD`: 代表5プリセットの直列化を insta スナップショットで固定(roadmap M2a)
//! 代表ボード: 重み・括弧タグ・エイリアス入力・重複・other・ユーザーnegative を含む

#![allow(non_snake_case)]

use std::collections::HashMap;
use std::path::Path;

use sd_prompt_studio_backend::services::compose::{ComposeContext, SlotTagIn, compose};
use sd_prompt_studio_backend::services::presets::PresetRegistry;

fn tag(name: &str, weight: Option<f64>) -> SlotTagIn {
    SlotTagIn {
        name: name.to_string(),
        weight,
    }
}

/// 代表ボード(全プリセット共通の入力)
fn representative_slots() -> HashMap<String, Vec<SlotTagIn>> {
    HashMap::from([
        (
            "subject".to_string(),
            vec![tag("1girl", None), tag("solo", None)],
        ),
        (
            "character".to_string(),
            vec![tag("hatsune miku (vocaloid)", None)],
        ),
        ("rating".to_string(), vec![tag("general", None)]),
        (
            "expression".to_string(),
            vec![tag("smile", Some(0.8)), tag("blush", None)],
        ),
        // seifuku はエイリアス正準化で school uniform になり、直後の重複が落ちる
        (
            "attire".to_string(),
            vec![tag("seifuku", None), tag("school uniform", None)],
        ),
        ("framing".to_string(), vec![tag("from side", Some(0.5))]),
        ("location".to_string(), vec![tag("classroom", None)]),
        ("other".to_string(), vec![tag("holding book", None)]),
        ("negative".to_string(), vec![tag("extra fingers", None)]),
    ])
}

#[test]
fn 代表5プリセットの直列化スナップショット() {
    let seeds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models");
    let registry = PresetRegistry::load(&seeds).unwrap();
    // エイリアスは代表1対のみ(実カタログ非依存でテストを決定論化)
    let aliases = HashMap::from([("seifuku".to_string(), "school uniform".to_string())]);

    for preset in registry.all() {
        let out = compose(
            &representative_slots(),
            &ComposeContext {
                preset,
                aliases: &aliases,
            },
        )
        .unwrap();
        insta::assert_json_snapshot!(preset.id.as_str(), out);
    }
}
