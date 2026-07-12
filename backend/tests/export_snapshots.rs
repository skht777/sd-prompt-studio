//! `DoD`: 代表ボード(LoRA 込み)×5プリセットの export を insta で固定(m4-design §7)
//! - text / wildcard は 5 プリセット全部(`gen_params`・ネガ・品質タグのプリセット差を固定)
//! - json はプリセット非依存(model 文字列のみ差)のため先頭プリセット+メタ付きの 1 本

#![allow(non_snake_case)]

use std::collections::HashMap;
use std::path::Path;

use sd_prompt_studio_backend::services::compose::{ComposeContext, LoraIn, SlotTagIn};
use sd_prompt_studio_backend::services::export::{ExportFormat, ExportInput, export};
use sd_prompt_studio_backend::services::presets::PresetRegistry;

fn tag(name: &str, weight: Option<f64>) -> SlotTagIn {
    SlotTagIn {
        name: name.to_string(),
        weight,
    }
}

/// 代表ボード(`compose_snapshots` と同型: 重み・括弧・エイリアス・重複・other・negative)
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

/// 代表 LoRA(text の <lora:…> 行をスナップショットで担保する — m4-design §7)
fn representative_loras() -> Vec<LoraIn> {
    vec![LoraIn {
        name: "HS-Rhapsodic".to_string(),
        model_weight: 0.7,
        clip_weight: 0.4,
    }]
}

#[test]
fn 代表5プリセットのtext_wildcardエクスポートスナップショット() {
    let seeds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models");
    let registry = PresetRegistry::load(&seeds).unwrap();
    let aliases = HashMap::from([("seifuku".to_string(), "school uniform".to_string())]);
    let slots = representative_slots();
    let loras = representative_loras();

    for preset in registry.all() {
        for (format, label) in [
            (ExportFormat::Text, "text"),
            (ExportFormat::Wildcard, "wildcard"),
        ] {
            let out = export(
                &ExportInput {
                    slots: &slots,
                    loras: &loras,
                    format,
                    name: None,
                    exported_at: None,
                },
                &ComposeContext {
                    preset,
                    aliases: &aliases,
                },
            )
            .unwrap();
            insta::assert_json_snapshot!(format!("{}_{label}", preset.id), out);
        }
    }
}

#[test]
fn json形式のメタ付きエクスポートスナップショット() {
    let seeds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models");
    let registry = PresetRegistry::load(&seeds).unwrap();
    let preset = &registry.all()[0];
    let aliases = HashMap::new();
    let slots = representative_slots();
    let loras = representative_loras();

    let out = export(
        &ExportInput {
            slots: &slots,
            loras: &loras,
            format: ExportFormat::Json,
            name: Some("代表レシピ"),
            exported_at: Some("2026-07-13T00:00:00.000Z"),
        },
        &ComposeContext {
            preset,
            aliases: &aliases,
        },
    )
    .unwrap();
    insta::assert_json_snapshot!("json_with_meta", out);
}
