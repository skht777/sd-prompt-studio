//! エクスポートエンジン(M4b — m4-design §5)
//!
//! ボード(slots/loras)を 3 形式のファイル集合 {files, notes} へ変換する純粋ロジック。
//! - text / wildcard は compose の正準化・直列化を経由する(同じボード → 同じタグ集合)
//! - json はボードのバックアップ(生 slots。正準化はロード後の compose に任せる)
//! - validate には依存しない(警告があってもエクスポートは成立)
//! - files は `BTreeMap` でキー順を決定化する(insta スナップショットの安定)

use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

use serde::Serialize;

use crate::services::compose::{
    CanonicalBoard, CanonicalTag, ComposeContext, ComposeError, LoraIn, SlotTagIn, canonicalize,
    content_axis_order, lora_suffix, serialize_board,
};
use crate::services::presets::QualityPosition;
use crate::services::tag_text::render_tag;

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error(transparent)]
    Compose(#[from] ComposeError),
    #[error("recipe.json の直列化に失敗: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Text,
    Wildcard,
    Json,
}

impl ExportFormat {
    /// リクエストの format 文字列を解釈する(`routers/compose.rs` の `Profile::parse` と同パターン)
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "text" => Some(Self::Text),
            "wildcard" => Some(Self::Wildcard),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

pub struct ExportInput<'a, S: BuildHasher> {
    pub slots: &'a HashMap<String, Vec<SlotTagIn>, S>,
    pub loras: &'a [LoraIn],
    pub format: ExportFormat,
    pub name: Option<&'a str>,
    pub exported_at: Option<&'a str>,
}

#[derive(Debug, Serialize)]
pub struct ExportOutput {
    pub files: BTreeMap<String, String>,
    pub notes: Vec<String>,
}

/// `recipe.json` の直列化形(キー順はフィールド宣言順。name / `exported_at` は省略時キーなし)
#[derive(Serialize)]
struct RecipeJson<'a> {
    schema: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    model: &'a str,
    memo: &'static str,
    slots: BTreeMap<&'a String, &'a Vec<SlotTagIn>>,
    loras: &'a [LoraIn],
    #[serde(skip_serializing_if = "Option::is_none")]
    exported_at: Option<&'a str>,
}

/// ボードを指定形式のファイル集合へ変換する。
/// 全形式で canonicalize を通し未知スロットを 拒否する(json も入口の値域は揃える)
pub fn export<S: BuildHasher>(
    input: &ExportInput<'_, S>,
    ctx: &ComposeContext<'_>,
) -> Result<ExportOutput, ExportError> {
    let board = canonicalize(input.slots, ctx)?;
    match input.format {
        ExportFormat::Json => json_export(input, ctx),
        ExportFormat::Text => Ok(text_export(&board, input.loras, ctx)),
        ExportFormat::Wildcard => Ok(wildcard_export(&board, ctx)),
    }
}

/// format=json: ボードのバックアップ(m4-design §5)。生 slots から空軸のみ落とす
fn json_export<S: BuildHasher>(
    input: &ExportInput<'_, S>,
    ctx: &ComposeContext<'_>,
) -> Result<ExportOutput, ExportError> {
    let recipe = RecipeJson {
        schema: "sd-prompt-studio/recipe@1",
        name: input.name,
        model: &ctx.preset.id,
        memo: "",
        slots: input
            .slots
            .iter()
            .filter(|(_, tags)| !tags.is_empty())
            .collect(),
        loras: input.loras,
        exported_at: input.exported_at,
    };
    let content = serde_json::to_string_pretty(&recipe)?;
    Ok(ExportOutput {
        files: BTreeMap::from([("recipe.json".to_string(), content + "\n")]),
        notes: Vec::new(),
    })
}

/// format=text: プレーンテキスト 1 ファイル(m4-design §5)
/// - ポジ + 空行 + "Negative prompt:" + ネガ + `gen_params` 注記 + `LoRA` 行を \n\n 連結
/// - ネガは compose の出力をそのまま使う(プリセット文字列を再パース・再エスケープしない)
/// - notes(`gen_params.notes`)空なら該当行を省く。ラベルにモデル固有値を持たない
fn text_export(board: &CanonicalBoard, loras: &[LoraIn], ctx: &ComposeContext<'_>) -> ExportOutput {
    let out = serialize_board(board, ctx);
    let gp = &ctx.preset.gen_params;
    let mut params = format!(
        "# CFG {} / Steps {} / Sampler {}",
        gp.cfg, gp.steps, gp.sampler
    );
    if !gp.notes.is_empty() {
        params.push_str("\n# ");
        params.push_str(&gp.notes);
    }

    let mut sections: Vec<String> = Vec::new();
    if !out.prompt.is_empty() {
        sections.push(out.prompt);
    }
    sections.push(format!("Negative prompt: {}", out.negative));
    sections.push(params);
    if !loras.is_empty() {
        sections.push(lora_suffix(loras));
    }
    ExportOutput {
        files: BTreeMap::from([("prompt.txt".to_string(), sections.join("\n\n") + "\n")]),
        notes: Vec::new(),
    }
}

/// format=wildcard: dynamic-prompts 互換のテンプレ+軸別 1 行(m4-design §5)
/// - 入力は canonicalize 済み(included のみ)。{}| を含むタグは構文衝突のため除外して通知
/// - テンプレは直列化順(`content_axis_order`)+ 品質タグの `quality_position` 駆動埋め込み
/// - negative は出力しない(選択肢化に馴染まない — notes で text 形式を案内)
fn wildcard_export(board: &CanonicalBoard, ctx: &ComposeContext<'_>) -> ExportOutput {
    let mut notes = vec![
        "prompt-template.txt と sdps/*.txt を dynamic-prompts の wildcards ディレクトリ直下に配置してください(__sdps/<axis>__ が sdps/<axis>.txt を参照します)".to_string(),
        "ネガティブは wildcard 出力に含まれません。text 形式を使ってください".to_string(),
    ];

    // dynamic-prompts の構文文字と衝突するタグは出力から除外して notes で通知する
    let (usable, excluded): (Vec<&CanonicalTag>, Vec<&CanonicalTag>) = board
        .content
        .iter()
        .filter(|t| t.included)
        .partition(|t| !t.name.contains(['{', '}', '|']));
    if !excluded.is_empty() {
        let names: Vec<&str> = excluded.iter().map(|t| t.name.as_str()).collect();
        notes.push(format!(
            "dynamic-prompts 構文と衝突するため出力から除外しました: {}",
            names.join(", ")
        ));
    }
    if usable.is_empty() {
        notes.push("ポジティブタグがありません(テンプレートは品質タグのみです)".to_string());
    }

    let mut files: BTreeMap<String, String> = BTreeMap::new();
    let mut refs: Vec<String> = Vec::new();
    for axis in content_axis_order(ctx.preset) {
        let line: Vec<String> = usable
            .iter()
            .filter(|t| t.axis == axis)
            .map(|t| render_tag(&t.name, t.weight))
            .collect();
        if line.is_empty() {
            continue;
        }
        refs.push(format!("__sdps/{axis}__"));
        files.insert(format!("sdps/{axis}.txt"), line.join(", ") + "\n");
    }

    // 品質タグはプリセット文字列を raw のまま quality_position 駆動の位置に埋め込む
    let quality = &ctx.preset.quality_tags;
    let mut parts: Vec<&str> = refs.iter().map(String::as_str).collect();
    if !quality.is_empty() {
        match ctx.preset.quality_position {
            QualityPosition::Tail => parts.push(quality),
            QualityPosition::Head => parts.insert(0, quality),
            QualityPosition::Both => {
                parts.insert(0, quality);
                parts.push(quality);
            }
        }
    }
    files.insert("prompt-template.txt".to_string(), parts.join(", ") + "\n");

    ExportOutput { files, notes }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::collections::HashMap;

    use crate::services::presets::{GenParams, ModelPreset, QualityPosition};

    use super::*;

    /// テスト用の最小プリセット(compose.rs の tests と同型。テスト入力の固定値は可)
    fn preset(position: QualityPosition) -> ModelPreset {
        ModelPreset {
            id: "test".into(),
            arch: "test".into(),
            name: "Test".into(),
            slot_order: [
                "subject",
                "character",
                "rating",
                "appearance",
                "expression",
                "attire",
                "activity",
                "nsfw_act",
                "framing",
                "location",
                "time_weather",
                "style",
                "quality",
            ]
            .iter()
            .map(ToString::to_string)
            .collect(),
            quality_tags: "masterpiece, best quality".into(),
            quality_position: position,
            negative_preset: "lowres, (worst quality, bad quality:1.2)".into(),
            year_tags: vec![],
            gen_params: GenParams {
                cfg: "4".into(),
                steps: "28".into(),
                sampler: "euler".into(),
                notes: String::new(),
            },
            emphasis_policy: "conservative".into(),
            tag_format: "danbooru".into(),
        }
    }

    fn aliases() -> HashMap<String, String> {
        HashMap::from([("seifuku".to_string(), "school uniform".to_string())])
    }

    fn tag(name: &str) -> SlotTagIn {
        SlotTagIn {
            name: name.to_string(),
            weight: None,
        }
    }

    fn wtag(name: &str, w: f64) -> SlotTagIn {
        SlotTagIn {
            name: name.to_string(),
            weight: Some(w),
        }
    }

    fn slots(pairs: &[(&str, Vec<SlotTagIn>)]) -> HashMap<String, Vec<SlotTagIn>> {
        pairs
            .iter()
            .map(|(axis, tags)| ((*axis).to_string(), tags.clone()))
            .collect()
    }

    fn lora(name: &str, model_weight: f64, clip_weight: f64) -> LoraIn {
        LoraIn {
            name: name.to_string(),
            model_weight,
            clip_weight,
        }
    }

    /// export を既定コンテキスト(tail プリセット)で呼ぶヘルパ
    fn run(
        s: &HashMap<String, Vec<SlotTagIn>>,
        loras: &[LoraIn],
        format: ExportFormat,
        name: Option<&str>,
        exported_at: Option<&str>,
    ) -> ExportOutput {
        let p = preset(QualityPosition::Tail);
        let a = aliases();
        export(
            &ExportInput {
                slots: s,
                loras,
                format,
                name,
                exported_at,
            },
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap()
    }

    #[test]
    fn json形式はschemaとボードを含むrecipe_jsonを返す() {
        let s = slots(&[("attire", vec![wtag("school uniform", 0.8)])]);
        let out = run(
            &s,
            &[lora("TestLoRA", 0.7, 0.4)],
            ExportFormat::Json,
            Some("マイレシピ"),
            Some("2026-07-13T00:00:00.000Z"),
        );
        let content = &out.files["recipe.json"];
        let v: serde_json::Value = serde_json::from_str(content).unwrap();
        assert_eq!(v["schema"], "sd-prompt-studio/recipe@1");
        assert_eq!(v["name"], "マイレシピ");
        assert_eq!(v["model"], "test");
        assert_eq!(v["memo"], "");
        assert_eq!(v["slots"]["attire"][0]["name"], "school uniform");
        assert_eq!(v["slots"]["attire"][0]["weight"], 0.8);
        assert_eq!(v["loras"][0]["name"], "TestLoRA");
        assert_eq!(v["exported_at"], "2026-07-13T00:00:00.000Z");
        assert!(out.notes.is_empty());
    }

    #[test]
    fn json形式はnameとexported_atの省略時にキーごと省く() {
        let s = slots(&[("attire", vec![tag("school uniform")])]);
        let out = run(&s, &[], ExportFormat::Json, None, None);
        let v: serde_json::Value = serde_json::from_str(&out.files["recipe.json"]).unwrap();
        let obj = v.as_object().unwrap();
        assert!(!obj.contains_key("name"));
        assert!(!obj.contains_key("exported_at"));
        assert_eq!(v["loras"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn json形式は空軸を落とし生slotsを保持する() {
        // 正準化しない(エイリアスは seifuku のまま)+ 空軸 expression は出力しない
        let s = slots(&[("attire", vec![tag("seifuku")]), ("expression", vec![])]);
        let out = run(&s, &[], ExportFormat::Json, None, None);
        let v: serde_json::Value = serde_json::from_str(&out.files["recipe.json"]).unwrap();
        assert_eq!(v["slots"]["attire"][0]["name"], "seifuku");
        assert!(!v["slots"].as_object().unwrap().contains_key("expression"));
    }

    #[test]
    fn 未知スロットはUnknownSlotエラーを返す() {
        let s = slots(&[("hairstyle", vec![tag("bob cut")])]);
        let p = preset(QualityPosition::Tail);
        let a = aliases();
        let err = export(
            &ExportInput {
                slots: &s,
                loras: &[],
                format: ExportFormat::Json,
                name: None,
                exported_at: None,
            },
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap_err();
        assert!(matches!(
            err,
            ExportError::Compose(ComposeError::UnknownSlot(k)) if k == "hairstyle"
        ));
    }

    #[test]
    fn formatのparseは3形式のみ受理する() {
        assert_eq!(ExportFormat::parse("text"), Some(ExportFormat::Text));
        assert_eq!(
            ExportFormat::parse("wildcard"),
            Some(ExportFormat::Wildcard)
        );
        assert_eq!(ExportFormat::parse("json"), Some(ExportFormat::Json));
        assert_eq!(ExportFormat::parse("zip"), None);
    }

    #[test]
    fn text形式はポジとNegative行とgen_params注記を含む() {
        let s = slots(&[
            ("expression", vec![wtag("smile", 0.8)]),
            ("negative", vec![tag("extra fingers")]),
        ]);
        let out = run(&s, &[], ExportFormat::Text, None, None);
        assert_eq!(out.files.len(), 1);
        assert_eq!(
            out.files["prompt.txt"],
            "(smile:0.8), masterpiece, best quality\n\n\
             Negative prompt: lowres, (worst quality, bad quality:1.2), extra fingers\n\n\
             # CFG 4 / Steps 28 / Sampler euler\n"
        );
        assert!(out.notes.is_empty());
    }

    #[test]
    fn text形式はgen_paramsのnotesが非空なら注記2行目を出す() {
        let mut p = preset(QualityPosition::Tail);
        p.gen_params.notes = "強調は控えめに".into();
        let a = aliases();
        let s = slots(&[("expression", vec![tag("smile")])]);
        let out = export(
            &ExportInput {
                slots: &s,
                loras: &[],
                format: ExportFormat::Text,
                name: None,
                exported_at: None,
            },
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap();
        assert!(
            out.files["prompt.txt"]
                .contains("# CFG 4 / Steps 28 / Sampler euler\n# 強調は控えめに\n")
        );
    }

    #[test]
    fn text形式はLoRAがあれば末尾に行を置く() {
        let s = slots(&[("expression", vec![tag("smile")])]);
        let out = run(
            &s,
            &[lora("TestLoRA", 0.7, 0.4)],
            ExportFormat::Text,
            None,
            None,
        );
        assert!(out.files["prompt.txt"].ends_with("\n\n<lora:TestLoRA:0.7:0.4>\n"));
    }

    #[test]
    fn text形式はLoRAのみのボードでも成立する() {
        // スロット全空 + LoRA あり: ポジは品質タグのみ(compose の既存挙動)+ lora 行
        let s = HashMap::new();
        let out = run(&s, &[lora("x", 1.0, 1.0)], ExportFormat::Text, None, None);
        let content = &out.files["prompt.txt"];
        assert!(content.starts_with("masterpiece, best quality\n\n"));
        assert!(content.contains("<lora:x:1:1>"));
    }

    #[test]
    fn wildcard形式は直列化順のテンプレと軸別1行ファイルを出す() {
        let s = slots(&[
            ("attire", vec![tag("seifuku"), wtag("school uniform", 0.8)]),
            ("expression", vec![tag("smile")]),
            ("other", vec![tag("holding book")]),
        ]);
        let out = run(&s, &[], ExportFormat::Wildcard, None, None);
        // 直列化順: expression → attire → other(末尾)、品質は tail 埋め込み
        assert_eq!(
            out.files["prompt-template.txt"],
            "__sdps/expression__, __sdps/attire__, __sdps/other__, masterpiece, best quality\n"
        );
        assert_eq!(out.files["sdps/expression.txt"], "smile\n");
        // canonicalize 済み: seifuku → school uniform(先勝ち)。重複の重み付き2個目は落ちる
        assert_eq!(out.files["sdps/attire.txt"], "school uniform\n");
        assert_eq!(out.files["sdps/other.txt"], "holding book\n");
        // 配置手順とネガ案内が notes に載る
        assert!(out.notes.iter().any(|n| n.contains("wildcards")));
        assert!(out.notes.iter().any(|n| n.contains("text 形式")));
    }

    #[test]
    fn wildcard形式は空軸の参照とファイルを出さない() {
        let s = slots(&[("expression", vec![tag("smile")])]);
        let out = run(&s, &[], ExportFormat::Wildcard, None, None);
        assert!(!out.files["prompt-template.txt"].contains("__sdps/attire__"));
        assert!(!out.files.contains_key("sdps/attire.txt"));
    }

    #[test]
    fn wildcard形式は重み記法とエスケープで軸ファイルを描画する() {
        let s = slots(&[("character", vec![wtag("hatsune miku (vocaloid)", 1.2)])]);
        let out = run(&s, &[], ExportFormat::Wildcard, None, None);
        assert_eq!(
            out.files["sdps/character.txt"],
            "(hatsune miku \\(vocaloid\\):1.2)\n"
        );
    }

    #[test]
    fn wildcard形式は構文衝突タグを除外してnotesで通知する() {
        let s = slots(&[
            ("expression", vec![tag("smile"), tag("weird{tag}")]),
            ("attire", vec![tag("pipe|tag")]),
        ]);
        let out = run(&s, &[], ExportFormat::Wildcard, None, None);
        assert_eq!(out.files["sdps/expression.txt"], "smile\n");
        // attire は衝突除外で空になりファイルも参照も出ない
        assert!(!out.files.contains_key("sdps/attire.txt"));
        assert!(!out.files["prompt-template.txt"].contains("attire"));
        let note = out.notes.iter().find(|n| n.contains("除外")).unwrap();
        assert!(note.contains("weird{tag}"));
        assert!(note.contains("pipe|tag"));
    }

    #[test]
    fn wildcard形式はquality_position_headで品質を先頭に埋め込む() {
        let p = preset(QualityPosition::Head);
        let a = aliases();
        let s = slots(&[("expression", vec![tag("smile")])]);
        let out = export(
            &ExportInput {
                slots: &s,
                loras: &[],
                format: ExportFormat::Wildcard,
                name: None,
                exported_at: None,
            },
            &ComposeContext {
                preset: &p,
                aliases: &a,
            },
        )
        .unwrap();
        assert_eq!(
            out.files["prompt-template.txt"],
            "masterpiece, best quality, __sdps/expression__\n"
        );
    }

    #[test]
    fn wildcard形式はポジゼロでnotes通知しテンプレは品質のみになる() {
        let out = run(&HashMap::new(), &[], ExportFormat::Wildcard, None, None);
        assert_eq!(
            out.files["prompt-template.txt"],
            "masterpiece, best quality\n"
        );
        assert!(
            out.notes
                .iter()
                .any(|n| n.contains("ポジティブタグがありません"))
        );
    }
}
