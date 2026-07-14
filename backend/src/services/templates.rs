//! テンプレート(templates)seeds のローダー(M5 設計 §4)
//! - seeds/templates/*.yaml を読み、構造を検証する
//! - 不正 YAML・空ディレクトリ・id 重複・slots キーが内容軸外・空 slots は
//!   Err(起動エラー — 縮退しない)

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::defaults::CONTENT_AXES;
use super::presets::{PresetError, PresetRegistry};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Template {
    pub id: String,
    pub label: String,
    pub description: String,
    pub target_preset: String,
    /// 軸名 → タグ列(BTreeMap: レスポンスのキー順を決定論に保つ)
    pub slots: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct TemplateSeeds {
    templates: Vec<Template>,
    /// id → 実ファイル名のマッピング。`validate_against` のエラー報告で実ファイル名を参照する
    files: std::collections::HashMap<String, String>,
}

// テンプレ 1 本分の構造検証(slots キーが内容軸外 / 空 slots / 空タグリスト)。
// file は実ファイル名で報告する。target_preset の実在性は validate_against が担う
fn validate_template(file: &str, t: &Template) -> Result<(), PresetError> {
    if t.slots.is_empty() {
        return Err(PresetError::InvalidValue {
            file: file.to_string(),
            detail: format!("{} の slots が空です", t.id),
        });
    }
    for (axis, tags) in &t.slots {
        if !CONTENT_AXES.contains(&axis.as_str()) {
            return Err(PresetError::InvalidValue {
                file: file.to_string(),
                detail: format!("{} に内容軸外のキー: {axis}", t.id),
            });
        }
        if tags.is_empty() {
            return Err(PresetError::InvalidValue {
                file: file.to_string(),
                detail: format!("{} の {axis} のタグが空です", t.id),
            });
        }
    }
    Ok(())
}

impl TemplateSeeds {
    /// seeds/templates/*.yaml をファイル名順に読み込んで検証する
    pub fn load(seeds_dir: &Path) -> Result<Self, PresetError> {
        // ディレクトリエントリの読み取り失敗も起動エラー(握り潰さない)
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(seeds_dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "yaml") {
                entries.push(path);
            }
        }
        entries.sort();

        let mut templates = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut files = std::collections::HashMap::new();
        for path in entries {
            let file = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let body = std::fs::read_to_string(&path)?;
            let t: Template =
                serde_norway::from_str(&body).map_err(|source| PresetError::Parse {
                    file: file.clone(),
                    source,
                })?;
            validate_template(&file, &t)?;
            if !seen.insert(t.id.clone()) {
                return Err(PresetError::DuplicateId(t.id));
            }
            files.insert(t.id.clone(), file);
            templates.push(t);
        }
        if templates.is_empty() {
            return Err(PresetError::Empty("templates/*.yaml".to_string()));
        }
        Ok(Self { templates, files })
    }

    #[must_use]
    pub fn all(&self) -> &[Template] {
        &self.templates
    }

    /// 各 template の `target_preset` が実在プリセット id かどうかを検証する
    pub fn validate_against(&self, presets: &PresetRegistry) -> Result<(), PresetError> {
        for t in &self.templates {
            if !presets.all().iter().any(|p| p.id == t.target_preset) {
                let file = self
                    .files
                    .get(&t.id)
                    .cloned()
                    .unwrap_or_else(|| format!("{}.yaml", t.id));
                return Err(PresetError::InvalidValue {
                    file,
                    detail: format!("未知の target_preset: {}", t.target_preset),
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    fn real_seeds_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/templates")
    }

    #[test]
    fn 実seedsから7本のテンプレを読み込める() {
        let seeds = TemplateSeeds::load(&real_seeds_dir()).unwrap();
        assert_eq!(seeds.all().len(), 7);
        let t = seeds
            .all()
            .iter()
            .find(|t| t.id == "portrait-closeup")
            .unwrap();
        assert_eq!(t.target_preset, "illustrious-xl-v10");
        assert!(t.slots["subject"].contains(&"1girl".to_string()));
    }

    #[test]
    fn 内容軸外のキーは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("bad.yaml"),
            "id: bad\nlabel: t\ndescription: d\ntarget_preset: p\nslots:\n  quality: [masterpiece]\n",
        )
        .unwrap();
        let err = TemplateSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn id重複は起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        let body =
            "id: dup\nlabel: t\ndescription: d\ntarget_preset: p\nslots:\n  subject: [1girl]\n";
        std::fs::write(dir.path().join("a.yaml"), body).unwrap();
        std::fs::write(dir.path().join("b.yaml"), body).unwrap();
        let err = TemplateSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::DuplicateId(_)));
    }

    #[test]
    fn 未知のtarget_presetはvalidate_againstでエラーになる() {
        let presets =
            PresetRegistry::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models"))
                .unwrap();
        // 負例: 実在しないプリセット id を持つテンプレはエラー
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("x.yaml"),
            "id: x\nlabel: t\ndescription: d\ntarget_preset: no-such-preset\nslots:\n  subject: [1girl]\n",
        )
        .unwrap();
        let seeds = TemplateSeeds::load(dir.path()).unwrap();
        let err = seeds.validate_against(&presets).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn validate_againstのエラーは実ファイル名を報告する() {
        let presets =
            PresetRegistry::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models"))
                .unwrap();
        let dir = tempfile::tempdir().unwrap();
        // ファイル名(mismatch.yaml)と id(different-id)を意図的に乖離させる
        std::fs::write(
            dir.path().join("mismatch.yaml"),
            "id: different-id\nlabel: t\ndescription: d\ntarget_preset: no-such-preset\nslots:\n  subject: [1girl]\n",
        )
        .unwrap();
        let seeds = TemplateSeeds::load(dir.path()).unwrap();
        let err = seeds.validate_against(&presets).unwrap_err();
        match err {
            PresetError::InvalidValue { file, .. } => assert_eq!(file, "mismatch.yaml"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn 実seedsのtarget_presetは全て実在プリセットと整合している() {
        let seeds = TemplateSeeds::load(&real_seeds_dir()).unwrap();
        let presets =
            PresetRegistry::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/models"))
                .unwrap();
        seeds.validate_against(&presets).unwrap();
    }

    #[test]
    fn 空ディレクトリは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        let err = TemplateSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Empty(_)));
    }

    #[test]
    fn 空slotsは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("empty.yaml"),
            "id: empty\nlabel: t\ndescription: d\ntarget_preset: p\nslots: {}\n",
        )
        .unwrap();
        let err = TemplateSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }

    #[test]
    fn 不正なyamlは起動エラーになる() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("bad.yaml"), "id: [broken\n").unwrap();
        let err = TemplateSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Parse { .. }));
    }
}
