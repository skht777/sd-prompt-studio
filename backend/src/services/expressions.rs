//! 表情辞書のロード(seeds/expressions/*.yaml。M3 設計 §1)
//!
//! - 起動時に一度だけロードし `AppState` に保持する(表情デザイナー用の配信 API はこれを参照するのみ)
//! - `emotion` は七情 + 無の 13 値、`intensity` は 1..=3 のみ許容(値域外は起動エラー)
//! - id 重複(presets・groups)・不正 YAML・presets 空は起動エラー(縮退起動しない — presets.rs と同方針)

use std::collections::HashSet;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::presets::PresetError;

/// emotion が取りうる 13 値(七情カタログ + 無。M3 設計 §1)
const VALID_EMOTIONS: [&str; 13] = [
    "無", "喜", "怒", "哀", "楽", "愛", "悪", "欲", "惧", "思", "恐", "驚", "恥",
];

/// intensity が取りうる範囲(1: 弱 〜 3: 強)
const VALID_INTENSITY_RANGE: std::ops::RangeInclusive<u8> = 1..=3;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ExpressionPreset {
    pub id: String,
    pub emotion: String,
    pub label: String,
    pub intensity: u8,
    pub tags: Vec<String>,
}

/// パーツ別調整グループ(FACS AU をベースにグループ化。同グループ内は選択で置換される)
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PartGroup {
    pub id: String,
    pub label: String,
    pub tags: Vec<String>,
}

/// 連動候補(trigger がドラフトにあるとき tags を提案する)
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ExpressionLink {
    pub trigger: String,
    pub tags: Vec<String>,
    pub reason: String,
}

/// seeds/expressions/*.yaml 全体(表情プリセット・パーツグループ・連動候補)
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ExpressionSeeds {
    pub presets: Vec<ExpressionPreset>,
    pub groups: Vec<PartGroup>,
    pub links: Vec<ExpressionLink>,
}

#[derive(Deserialize)]
struct PresetsFile {
    presets: Vec<ExpressionPreset>,
}

#[derive(Deserialize)]
struct GroupsFile {
    groups: Vec<PartGroup>,
}

#[derive(Deserialize)]
struct LinksFile {
    links: Vec<ExpressionLink>,
}

/// `seeds_dir` 直下の `file_name` を読み込み YAML パースする(`SlotSeeds::load` と同型)
fn read_yaml<T: DeserializeOwned>(seeds_dir: &Path, file_name: &str) -> Result<T, PresetError> {
    let body = std::fs::read_to_string(seeds_dir.join(file_name))?;
    serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
        file: file_name.to_string(),
        source,
    })
}

/// presets の値域(emotion・intensity)と id 重複を検証する
fn validate_presets(presets: &[ExpressionPreset]) -> Result<(), PresetError> {
    if presets.is_empty() {
        return Err(PresetError::Empty("presets.yaml".to_string()));
    }
    let mut seen_ids = HashSet::new();
    for preset in presets {
        if !seen_ids.insert(preset.id.clone()) {
            return Err(PresetError::DuplicateId(preset.id.clone()));
        }
        if !VALID_EMOTIONS.contains(&preset.emotion.as_str()) {
            return Err(PresetError::InvalidValue {
                file: "presets.yaml".to_string(),
                detail: format!("{} の emotion が不正: {}", preset.id, preset.emotion),
            });
        }
        if !VALID_INTENSITY_RANGE.contains(&preset.intensity) {
            return Err(PresetError::InvalidValue {
                file: "presets.yaml".to_string(),
                detail: format!("{} の intensity が範囲外: {}", preset.id, preset.intensity),
            });
        }
    }
    Ok(())
}

/// groups の id 重複を検証する
fn validate_groups(groups: &[PartGroup]) -> Result<(), PresetError> {
    let mut seen_ids = HashSet::new();
    for group in groups {
        if !seen_ids.insert(group.id.clone()) {
            return Err(PresetError::DuplicateId(group.id.clone()));
        }
    }
    Ok(())
}

impl ExpressionSeeds {
    pub fn load(seeds_dir: &Path) -> Result<Self, PresetError> {
        let presets = read_yaml::<PresetsFile>(seeds_dir, "presets.yaml")?.presets;
        let groups = read_yaml::<GroupsFile>(seeds_dir, "parts.yaml")?.groups;
        let links = read_yaml::<LinksFile>(seeds_dir, "links.yaml")?.links;

        validate_presets(&presets)?;
        validate_groups(&groups)?;

        Ok(Self {
            presets,
            groups,
            links,
        })
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::path::Path;

    use super::*;

    fn expressions_seeds_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/expressions")
    }

    /// 破損 presets.yaml のテスト用に、実 seeds の parts.yaml / links.yaml を tempdir へ複製する
    fn copy_valid_parts_and_links(dest_dir: &Path) {
        for file_name in ["parts.yaml", "links.yaml"] {
            std::fs::copy(
                expressions_seeds_dir().join(file_name),
                dest_dir.join(file_name),
            )
            .unwrap();
        }
    }

    #[test]
    fn 実seedsの表情辞書をロードできる() {
        let dir = expressions_seeds_dir();
        let seeds = ExpressionSeeds::load(&dir).unwrap();
        assert_eq!(seeds.presets.len(), 26);
        let joy = seeds.presets.iter().find(|p| p.id == "joy").unwrap();
        assert_eq!(joy.emotion, "喜");
        assert_eq!(joy.intensity, 2);
        assert!(joy.tags.contains(&"sparkling eyes".to_string()));
        assert_eq!(seeds.groups.len(), 8);
        assert!(seeds.groups.iter().any(|g| g.id == "catchlight"));
        assert!(seeds.links.iter().any(|l| l.trigger == "smile"));
    }

    #[test]
    fn presetsが空だとエラー() {
        let dir = tempfile::tempdir().unwrap();
        copy_valid_parts_and_links(dir.path());
        std::fs::write(dir.path().join("presets.yaml"), "presets: []\n").unwrap();
        let err = ExpressionSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Empty(_)));
    }

    #[test]
    fn emotionが13値外だとエラー() {
        let dir = tempfile::tempdir().unwrap();
        copy_valid_parts_and_links(dir.path());
        std::fs::write(
            dir.path().join("presets.yaml"),
            "presets:\n  - { id: x, emotion: 未定義, label: \"x\", intensity: 1, tags: [smile] }\n",
        )
        .unwrap();
        let err = ExpressionSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn intensityが範囲外だとエラー() {
        let dir = tempfile::tempdir().unwrap();
        copy_valid_parts_and_links(dir.path());
        std::fs::write(
            dir.path().join("presets.yaml"),
            "presets:\n  - { id: x, emotion: 喜, label: \"x\", intensity: 0, tags: [smile] }\n",
        )
        .unwrap();
        let err = ExpressionSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn idが重複するとエラー() {
        let dir = tempfile::tempdir().unwrap();
        copy_valid_parts_and_links(dir.path());
        std::fs::write(
            dir.path().join("presets.yaml"),
            "presets:\n  - { id: dup, emotion: 喜, label: \"a\", intensity: 1, tags: [smile] }\n  - { id: dup, emotion: 哀, label: \"b\", intensity: 1, tags: [sad] }\n",
        )
        .unwrap();
        let err = ExpressionSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::DuplicateId(id) if id == "dup"));
    }

    #[test]
    fn presets_yamlが欠落しているとエラー() {
        let dir = tempfile::tempdir().unwrap();
        copy_valid_parts_and_links(dir.path());
        let err = ExpressionSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Io(_)));
    }

    #[test]
    fn グループidが重複するとエラー() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(
            expressions_seeds_dir().join("presets.yaml"),
            dir.path().join("presets.yaml"),
        )
        .unwrap();
        std::fs::copy(
            expressions_seeds_dir().join("links.yaml"),
            dir.path().join("links.yaml"),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("parts.yaml"),
            "groups:\n  - { id: eyes, label: a, tags: [smile] }\n  - { id: eyes, label: b, tags: [frown] }\n",
        )
        .unwrap();
        let err = ExpressionSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::DuplicateId(id) if id == "eyes"));
    }
}
