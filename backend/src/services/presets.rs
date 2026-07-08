//! モデルプリセット・静的シードのロード(seeds/ YAML 駆動。spec-product §2.2 / M2 設計 §1,§3)
//!
//! - 起動時に一度だけロードし `AppState` に保持する(compose は純粋関数のまま参照を受ける)
//! - `slot_order` は 12 コンテンツ軸の完備を検証する(quality エントリは任意で、直列化では無視される)
//! - 不正 YAML・id 重複・軸欠けは起動エラー(縮退起動しない — プリセットは機能の中核のため)

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// `slot_order` が必ず含むべきコンテンツ軸(spec-product §2.1 の subject〜style)。
/// quality のみ任意で許容(直列化では無視)。other/negative を含む未知の軸は
/// `UnknownSlotAxis` の起動エラーになる(M2b の値域検証)
pub const REQUIRED_SLOT_AXES: [&str; 12] = [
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
];

#[derive(Debug, thiserror::Error)]
pub enum PresetError {
    #[error("seeds の読み込みに失敗: {0}")]
    Io(#[from] std::io::Error),
    #[error("{file} のパースに失敗: {source}")]
    Parse {
        file: String,
        #[source]
        source: serde_norway::Error,
    },
    #[error("プリセット id が重複: {0}")]
    DuplicateId(String),
    #[error("{file} の slot_order に軸がありません: {axis}")]
    MissingSlotAxis { file: String, axis: String },
    #[error("{file} の slot_order に未知の軸があります: {axis}")]
    UnknownSlotAxis { file: String, axis: String },
    #[error("プリセットが1つもありません: {0}")]
    Empty(String),
    #[error("{file} の値が不正: {detail}")]
    InvalidValue { file: String, detail: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QualityPosition {
    Tail,
    Head,
    Both,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct GenParams {
    pub cfg: String,
    pub steps: String,
    pub sampler: String,
    pub notes: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModelPreset {
    pub id: String,
    pub arch: String,
    pub name: String,
    pub slot_order: Vec<String>,
    pub quality_tags: String,
    pub quality_position: QualityPosition,
    pub negative_preset: String,
    #[serde(default)]
    pub year_tags: Vec<String>,
    pub gen_params: GenParams,
    pub emphasis_policy: String,
    pub tag_format: String,
}

/// seeds/models/*.yaml の全プリセット(ファイル名昇順。先頭が UI の既定選択)
#[derive(Debug, Clone)]
pub struct PresetRegistry {
    presets: Vec<ModelPreset>,
}

impl PresetRegistry {
    pub fn load(models_dir: &Path) -> Result<Self, PresetError> {
        // entry の読み取りエラーも起動エラーにする(seeds は必須データのため握り潰さない)
        let mut files: Vec<_> = std::fs::read_dir(models_dir)?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "yaml"))
            .collect();
        files.sort();

        let mut presets = Vec::new();
        let mut seen = HashSet::new();
        for path in files {
            let file = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let body = std::fs::read_to_string(&path)?;
            let preset: ModelPreset =
                serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
                    file: file.clone(),
                    source,
                })?;
            for axis in REQUIRED_SLOT_AXES {
                if !preset.slot_order.iter().any(|s| s == axis) {
                    return Err(PresetError::MissingSlotAxis {
                        file,
                        axis: axis.to_string(),
                    });
                }
            }
            // slot_order は 12 コンテンツ軸 + quality のみ許容する
            // (negative や other を書くと直列化対象に混入するため起動エラーにする)
            for axis in &preset.slot_order {
                if axis != "quality" && !REQUIRED_SLOT_AXES.contains(&axis.as_str()) {
                    return Err(PresetError::UnknownSlotAxis {
                        file,
                        axis: axis.clone(),
                    });
                }
            }
            if !seen.insert(preset.id.clone()) {
                return Err(PresetError::DuplicateId(preset.id));
            }
            presets.push(preset);
        }
        if presets.is_empty() {
            return Err(PresetError::Empty(models_dir.display().to_string()));
        }
        Ok(Self { presets })
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&ModelPreset> {
        self.presets.iter().find(|p| p.id == id)
    }

    #[must_use]
    pub fn all(&self) -> &[ModelPreset] {
        &self.presets
    }
}

/// subject / rating の静的シード(seeds/slots/*.yaml。M2 設計 §1)
#[derive(Debug, Clone, Serialize)]
pub struct SlotSeeds {
    pub subject: Vec<String>,
    pub rating: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SlotSeedFile {
    tags: Vec<String>,
}

impl SlotSeeds {
    pub fn load(slots_dir: &Path) -> Result<Self, PresetError> {
        let read = |name: &str| -> Result<Vec<String>, PresetError> {
            let path = slots_dir.join(name);
            let body = std::fs::read_to_string(&path)?;
            let f: SlotSeedFile =
                serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
                    file: name.to_string(),
                    source,
                })?;
            Ok(f.tags)
        };
        Ok(Self {
            subject: read("subject.yaml")?,
            rating: read("rating.yaml")?,
        })
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::path::Path;

    use super::*;

    fn seeds_models_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models")
    }

    #[test]
    fn 既存のnoobaiプリセットをロードできる() {
        let reg = PresetRegistry::load(&seeds_models_dir()).unwrap();
        let p = reg.get("noobai-xl-vpred").unwrap();
        assert_eq!(p.name, "NoobAI XL (V-pred)");
        assert_eq!(p.quality_position, QualityPosition::Tail);
        assert_eq!(p.slot_order.len(), 13);
        assert!(p.quality_tags.contains("masterpiece"));
        assert!(p.negative_preset.contains("lowres"));
    }

    #[test]
    fn 不明なidはNoneを返す() {
        let reg = PresetRegistry::load(&seeds_models_dir()).unwrap();
        assert!(reg.get("no-such-model").is_none());
    }

    #[test]
    fn slot_orderに必須軸が欠けるプリセットはエラー() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("broken.yaml"),
            "id: broken\narch: x\nname: B\nslot_order: [subject, quality]\nquality_tags: \"a\"\nquality_position: tail\nnegative_preset: \"n\"\ngen_params: {cfg: \"1\", steps: \"1\", sampler: \"e\", notes: \"\"}\nemphasis_policy: conservative\ntag_format: danbooru\n",
        )
        .unwrap();
        let err = PresetRegistry::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::MissingSlotAxis { .. }));
    }

    #[test]
    fn idが重複するとエラー() {
        let dir = tempfile::tempdir().unwrap();
        let body =
            std::fs::read_to_string(seeds_models_dir().join("noobai-xl-vpred.yaml")).unwrap();
        std::fs::write(dir.path().join("a.yaml"), &body).unwrap();
        std::fs::write(dir.path().join("b.yaml"), &body).unwrap();
        let err = PresetRegistry::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::DuplicateId(id) if id == "noobai-xl-vpred"));
    }

    #[test]
    fn プリセットが1つも無いディレクトリはエラー() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            PresetRegistry::load(dir.path()).unwrap_err(),
            PresetError::Empty(_)
        ));
    }

    #[test]
    fn 代表5プリセットが揃っている() {
        let reg = PresetRegistry::load(&seeds_models_dir()).unwrap();
        let ids: Vec<&str> = reg.all().iter().map(|p| p.id.as_str()).collect();
        // ファイル名昇順 = UI の既定選択順
        assert_eq!(
            ids,
            [
                "illustrious-xl-v01",
                "illustrious-xl-v10",
                "noobai-xl-epred",
                "noobai-xl-vpred",
                "ntr-mix-recommend"
            ]
        );
    }

    #[test]
    fn 静的シードをロードできる() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/slots");
        let seeds = SlotSeeds::load(&dir).unwrap();
        assert!(seeds.subject.contains(&"1girl".to_string()));
        assert_eq!(
            seeds.rating,
            ["general", "sensitive", "questionable", "explicit"]
        );
    }

    #[test]
    fn slot_orderに未知の軸があるプリセットはエラー() {
        let dir = tempfile::tempdir().unwrap();
        let body = std::fs::read_to_string(seeds_models_dir().join("noobai-xl-vpred.yaml"))
            .unwrap()
            .replace("  - quality", "  - quality\n  - negative");
        std::fs::write(dir.path().join("bad.yaml"), body).unwrap();
        let err = PresetRegistry::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::UnknownSlotAxis { axis, .. } if axis == "negative"));
    }
}
