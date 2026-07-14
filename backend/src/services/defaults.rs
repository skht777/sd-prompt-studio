//! 軸別定番辞書(defaults)seeds のローダー(M5 設計 §3)
//! - seeds/defaults/*.yaml を読み、構造を検証する
//! - 不正 YAML・空・axis 重複・ファイル名と axis の不一致・未知の軸・空グループは
//!   Err(起動エラー — 縮退しない)

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::presets::PresetError;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DefaultGroup {
    pub label: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AxisDefaults {
    pub axis: String,
    pub groups: Vec<DefaultGroup>,
}

#[derive(Debug, Clone)]
pub struct DefaultSeeds {
    axes: Vec<AxisDefaults>,
}

/// スロット構造の内容軸(spec-product §2.1 の 15 軸から quality/negative を除く。
/// defaults の axis 検証と templates の slots キー検証が共用する)
pub const CONTENT_AXES: [&str; 13] = [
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
    "other",
];

// 定番辞書の 1 ファイル分の構造検証(未知の軸 / ファイル名と axis の不一致 / 空グループ)。
// file は実ファイル名で報告する。spec §3 の「軸不一致」= ファイル名(stem)と axis 値の不一致。
// タグの実在・post 数は pipeline validate_seeds が正で、ここでは起動可否に関わる分だけ検証する
fn validate_axis_defaults(file: &str, stem: &str, a: &AxisDefaults) -> Result<(), PresetError> {
    if !CONTENT_AXES.contains(&a.axis.as_str()) {
        return Err(PresetError::InvalidValue {
            file: file.to_string(),
            detail: format!("未知の軸: {}", a.axis),
        });
    }
    if stem != a.axis {
        return Err(PresetError::InvalidValue {
            file: file.to_string(),
            detail: format!("ファイル名と axis が不一致: {}", a.axis),
        });
    }
    if a.groups.is_empty() || a.groups.iter().any(|g| g.tags.is_empty()) {
        return Err(PresetError::InvalidValue {
            file: file.to_string(),
            detail: "空のグループがあります".to_string(),
        });
    }
    Ok(())
}

impl DefaultSeeds {
    /// seeds/defaults/*.yaml をファイル名順に読み込んで検証する
    pub fn load(seeds_dir: &Path) -> Result<Self, PresetError> {
        let mut axes = Vec::new();
        // ディレクトリエントリの読み取り失敗も起動エラー(握り潰さない)
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(seeds_dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "yaml") {
                entries.push(path);
            }
        }
        entries.sort();
        for path in entries {
            let file = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let stem = path
                .file_stem()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let body = std::fs::read_to_string(&path)?;
            let a: AxisDefaults =
                serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
                    file: file.clone(),
                    source,
                })?;
            validate_axis_defaults(&file, &stem, &a)?;
            axes.push(a);
        }
        // 空ディレクトリは起動エラー。axis の重複は stem=axis 強制により構造上あり得ない
        if axes.is_empty() {
            return Err(PresetError::Empty("defaults/*.yaml".to_string()));
        }
        Ok(Self { axes })
    }

    #[must_use]
    pub fn all(&self) -> &[AxisDefaults] {
        &self.axes
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn real_seeds_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/defaults")
    }

    #[test]
    fn 実seedsから7軸の定番辞書を読み込める() {
        let seeds = DefaultSeeds::load(&real_seeds_dir()).unwrap();
        assert_eq!(seeds.all().len(), 7);
        let framing = seeds.all().iter().find(|a| a.axis == "framing").unwrap();
        assert!(!framing.groups.is_empty());
        assert!(framing.groups[0].tags.contains(&"from above".to_string()));
    }

    #[test]
    fn 空ディレクトリは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        let err = DefaultSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Empty(_)));
    }

    #[test]
    fn ファイル名とaxisの不一致は起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("location.yaml"),
            "axis: framing\ngroups:\n  - label: a\n    tags: [x]\n",
        )
        .unwrap();
        let err = DefaultSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn 空グループは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("framing.yaml"),
            "axis: framing\ngroups:\n  - label: a\n    tags: []\n",
        )
        .unwrap();
        let err = DefaultSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn 未知の軸は起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("no_such_axis.yaml"),
            "axis: no_such_axis\ngroups:\n  - label: a\n    tags: [x]\n",
        )
        .unwrap();
        let err = DefaultSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn 不正なyamlは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("framing.yaml"), "axis: [broken\n").unwrap();
        let err = DefaultSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Parse { .. }));
    }
}
