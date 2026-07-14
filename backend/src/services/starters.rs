//! シーンの種(starters)seeds のローダー
//! - seeds/starters/presets.yaml を読み、構造を検証する
//! - 不正 YAML・空・6 軸外キー・id 重複は Err(起動エラー — 縮退しない)

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::presets::PresetError;

/// 種が触ってよい 6 軸(starters spec §1 の不変条件)
pub const STARTER_AXES: [&str; 6] = [
    "subject",
    "expression",
    "activity",
    "framing",
    "location",
    "time_weather",
];

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Starter {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub cluster: String,
    /// 軸名 → タグ列(BTreeMap: レスポンスのキー順を決定論に保つ)
    pub slots: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct StartersFile {
    starters: Vec<Starter>,
}

#[derive(Debug, Clone)]
pub struct StarterSeeds {
    starters: Vec<Starter>,
}

fn read_yaml<T: serde::de::DeserializeOwned>(
    seeds_dir: &Path,
    file_name: &str,
) -> Result<T, PresetError> {
    let body = std::fs::read_to_string(seeds_dir.join(file_name))?;
    serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
        file: file_name.to_string(),
        source,
    })
}

// 種の構造検証(空 / id 重複 / 6 軸外キー)。
// 軸数・タグ数・cluster 窓は pipeline validate_seeds が正で、ここでは起動可否に関わる分だけ検証する
fn validate_starters(starters: &[Starter]) -> Result<(), PresetError> {
    if starters.is_empty() {
        return Err(PresetError::Empty("starters/presets.yaml".to_string()));
    }
    let mut seen = std::collections::HashSet::new();
    for s in starters {
        if !seen.insert(s.id.as_str()) {
            return Err(PresetError::DuplicateId(s.id.clone()));
        }
        if let Some(bad) = s.slots.keys().find(|k| !STARTER_AXES.contains(&k.as_str())) {
            return Err(PresetError::InvalidValue {
                file: "starters/presets.yaml".to_string(),
                detail: format!("{} に許可外の軸: {bad}", s.id),
            });
        }
    }
    Ok(())
}

impl StarterSeeds {
    /// seeds/starters/presets.yaml を読み込んで検証する
    pub fn load(seeds_dir: &Path) -> Result<Self, PresetError> {
        let starters = read_yaml::<StartersFile>(seeds_dir, "presets.yaml")?.starters;
        validate_starters(&starters)?;
        Ok(Self { starters })
    }

    #[must_use]
    pub fn all(&self) -> &[Starter] {
        &self.starters
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn real_seeds_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/starters")
    }

    #[test]
    fn 実seedsから27件の種を読み込める() {
        let seeds = StarterSeeds::load(&real_seeds_dir()).unwrap();
        assert_eq!(seeds.all().len(), 27);
        let first = &seeds.all()[0];
        assert_eq!(first.id, "quiet-afterschool");
        assert_eq!(first.slots["subject"], vec!["1girl", "solo"]);
    }

    #[test]
    fn 六軸外キーは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("presets.yaml"),
            "starters:\n  - id: x\n    label: t\n    icon: i\n    cluster: c\n    slots:\n      attire: [towel]\n      location: [bathroom]\n      subject: [1girl, solo]\n",
        )
        .unwrap();
        let err = StarterSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn 空のstartersは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("presets.yaml"), "starters: []\n").unwrap();
        let err = StarterSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Empty(_)));
    }

    #[test]
    fn id重複は起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        let one = "  - id: dup\n    label: t\n    icon: i\n    cluster: c\n    slots:\n      subject: [1girl, solo]\n      location: [classroom]\n      time_weather: [sunset]\n";
        std::fs::write(
            dir.path().join("presets.yaml"),
            format!("starters:\n{one}{one}"),
        )
        .unwrap();
        let err = StarterSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::DuplicateId(_)));
    }
}
