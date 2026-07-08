//! 検証ルール辞書のロード(seeds/rules/*.yaml、M2 設計 §6)
//!
//! - 1 ルール 1 ファイル。スキーマ {rule, severity, params}(params の構造はルールごとに固有)
//! - 閾値・方言マーカー・矛盾ペア・置換辞書はすべて YAML 側に置く(Rust にハードコードしない)
//! - 起動時に一度だけロードし `AppState` に保持。欠落・不正 YAML は起動エラー
//!   (検証エンジンは M2b の中核機能のため縮退しない — presets と同方針)

use std::collections::BTreeMap;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// `RuleSet` が要求する全ファイル(欠落は起動エラー)
pub const RULE_FILES: [&str; 13] = [
    "token-overflow.yaml",
    "quality-cut.yaml",
    "chunk-straddle.yaml",
    "unknown-tag.yaml",
    "conflict.yaml",
    "dialect-mix.yaml",
    "negative-form.yaml",
    "neg-overload.yaml",
    "overweight.yaml",
    "quality-position.yaml",
    "escape.yaml",
    "expression-overload.yaml",
    "expression-incoherent.yaml",
];

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("ルール {file} の読み込みに失敗: {source}")]
    Io {
        file: String,
        #[source]
        source: std::io::Error,
    },
    #[error("ルール {file} のパースに失敗: {source}")]
    Parse {
        file: String,
        #[source]
        source: serde_norway::Error,
    },
    #[error("ルール {file} の rule フィールドがファイル名と不一致: {rule}")]
    NameMismatch { file: String, rule: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone)]
pub struct RuleMeta {
    pub severity: Severity,
}

#[derive(Debug, Clone)]
pub struct ConflictRule {
    pub severity: Severity,
    pub pairs: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct DialectRule {
    pub severity: Severity,
    pub applies_to_arch: Vec<String>,
    pub markers: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct NegativeFormRule {
    pub severity: Severity,
    /// 否定形(正準名)→ 置換先タグ。BTreeMap で警告の出力順を決定論化する
    pub replacements: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct TagCountRule {
    pub severity: Severity,
    pub max_tags: usize,
}

#[derive(Debug, Clone)]
pub struct OverweightRule {
    pub severity: Severity,
    pub max_weight: f64,
}

#[derive(Debug, Clone)]
pub struct QualityPositionRule {
    pub severity: Severity,
    pub vocab: Vec<String>,
}

/// 全 13 ルールの設定(起動時ロード済み)
#[derive(Debug, Clone)]
pub struct RuleSet {
    pub token_overflow: RuleMeta,
    pub quality_cut: RuleMeta,
    pub chunk_straddle: RuleMeta,
    pub unknown_tag: RuleMeta,
    pub escape: RuleMeta,
    pub conflict: ConflictRule,
    pub dialect_mix: DialectRule,
    pub negative_form: NegativeFormRule,
    pub neg_overload: TagCountRule,
    pub overweight: OverweightRule,
    pub quality_position: QualityPositionRule,
    pub expression_overload: TagCountRule,
    pub expression_incoherent: ConflictRule,
}

/// YAML の共通枠 {rule, severity, params}
#[derive(Deserialize)]
struct RuleFile<P> {
    rule: String,
    severity: Severity,
    #[serde(default)]
    params: P,
}

#[derive(Default, Deserialize)]
struct EmptyParams {}

#[derive(Default, Deserialize)]
struct ConflictParams {
    pairs: Vec<(String, String)>,
}

#[derive(Default, Deserialize)]
struct DialectParams {
    applies_to_arch: Vec<String>,
    markers: Vec<String>,
}

#[derive(Default, Deserialize)]
struct NegativeFormParams {
    replacements: BTreeMap<String, String>,
}

#[derive(Default, Deserialize)]
struct TagCountParams {
    max_tags: usize,
}

#[derive(Default, Deserialize)]
struct OverweightParams {
    max_weight: f64,
}

#[derive(Default, Deserialize)]
struct QualityPositionParams {
    vocab: Vec<String>,
}

/// 辞書値を検索側の正準形へ揃える(underscore・大文字・全角の混入を吸収)。
/// 判定は正準名どうしで行うため、辞書側の表記ゆれは「静かな不発火」につながる — load 時に吸収する
fn norm(s: &str) -> String {
    crate::services::query_norm::normalize_query(s)
}

fn load_rule<P: DeserializeOwned + Default>(
    dir: &Path,
    file: &str,
) -> Result<(Severity, P), RuleError> {
    let body = std::fs::read_to_string(dir.join(file)).map_err(|source| RuleError::Io {
        file: file.to_string(),
        source,
    })?;
    let parsed: RuleFile<P> = serde_norway::from_str(&body).map_err(|source| RuleError::Parse {
        file: file.to_string(),
        source,
    })?;
    // ファイル名(拡張子除く)と rule フィールドの一致を検証する(取り違え防止)
    let stem = file.trim_end_matches(".yaml");
    if parsed.rule != stem {
        return Err(RuleError::NameMismatch {
            file: file.to_string(),
            rule: parsed.rule,
        });
    }
    Ok((parsed.severity, parsed.params))
}

impl RuleSet {
    pub fn load(rules_dir: &Path) -> Result<Self, RuleError> {
        let (token_overflow, EmptyParams {}) = load_rule(rules_dir, "token-overflow.yaml")?;
        let (quality_cut, EmptyParams {}) = load_rule(rules_dir, "quality-cut.yaml")?;
        let (chunk_straddle, EmptyParams {}) = load_rule(rules_dir, "chunk-straddle.yaml")?;
        let (unknown_tag, EmptyParams {}) = load_rule(rules_dir, "unknown-tag.yaml")?;
        let (escape, EmptyParams {}) = load_rule(rules_dir, "escape.yaml")?;
        let (conflict_sev, conflict): (_, ConflictParams) = load_rule(rules_dir, "conflict.yaml")?;
        let (dialect_sev, dialect): (_, DialectParams) = load_rule(rules_dir, "dialect-mix.yaml")?;
        let (nf_sev, nf): (_, NegativeFormParams) = load_rule(rules_dir, "negative-form.yaml")?;
        let (overload_sev, overload): (_, TagCountParams) =
            load_rule(rules_dir, "neg-overload.yaml")?;
        let (ow_sev, ow): (_, OverweightParams) = load_rule(rules_dir, "overweight.yaml")?;
        let (qp_sev, qp): (_, QualityPositionParams) =
            load_rule(rules_dir, "quality-position.yaml")?;
        let (expr_overload_sev, expr_overload): (_, TagCountParams) =
            load_rule(rules_dir, "expression-overload.yaml")?;
        let (expr_incoherent_sev, expr_incoherent): (_, ConflictParams) =
            load_rule(rules_dir, "expression-incoherent.yaml")?;
        Ok(Self {
            token_overflow: RuleMeta {
                severity: token_overflow,
            },
            quality_cut: RuleMeta {
                severity: quality_cut,
            },
            chunk_straddle: RuleMeta {
                severity: chunk_straddle,
            },
            unknown_tag: RuleMeta {
                severity: unknown_tag,
            },
            escape: RuleMeta { severity: escape },
            conflict: ConflictRule {
                severity: conflict_sev,
                pairs: conflict
                    .pairs
                    .into_iter()
                    .map(|(a, b)| (norm(&a), norm(&b)))
                    .collect(),
            },
            dialect_mix: DialectRule {
                severity: dialect_sev,
                applies_to_arch: dialect.applies_to_arch,
                markers: dialect.markers.iter().map(|m| norm(m)).collect(),
            },
            negative_form: NegativeFormRule {
                severity: nf_sev,
                replacements: nf
                    .replacements
                    .into_iter()
                    .map(|(k, v)| (norm(&k), norm(&v)))
                    .collect(),
            },
            neg_overload: TagCountRule {
                severity: overload_sev,
                max_tags: overload.max_tags,
            },
            overweight: OverweightRule {
                severity: ow_sev,
                max_weight: ow.max_weight,
            },
            quality_position: QualityPositionRule {
                severity: qp_sev,
                vocab: qp.vocab.iter().map(|v| norm(v)).collect(),
            },
            expression_overload: TagCountRule {
                severity: expr_overload_sev,
                max_tags: expr_overload.max_tags,
            },
            expression_incoherent: ConflictRule {
                severity: expr_incoherent_sev,
                pairs: expr_incoherent
                    .pairs
                    .into_iter()
                    .map(|(a, b)| (norm(&a), norm(&b)))
                    .collect(),
            },
        })
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::path::Path;

    use super::*;

    fn rules_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/rules")
    }

    #[test]
    fn 実seedsの13ルールをロードできる() {
        let rules = RuleSet::load(&rules_dir()).unwrap();
        assert_eq!(rules.dialect_mix.severity, Severity::Error);
        assert!(rules.dialect_mix.markers.contains(&"score 9".to_string()));
        assert_eq!(rules.dialect_mix.applies_to_arch, ["illustrious", "noobai"]);
        assert_eq!(rules.neg_overload.max_tags, 30);
        assert!((rules.overweight.max_weight - 1.5).abs() < 1e-9);
        assert_eq!(
            rules.negative_form.replacements.get("without humans"),
            Some(&"no humans".to_string())
        );
        assert!(
            rules
                .conflict
                .pairs
                .contains(&("day".to_string(), "night".to_string()))
        );
        assert!(
            rules
                .quality_position
                .vocab
                .contains(&"masterpiece".to_string())
        );
        assert_eq!(rules.token_overflow.severity, Severity::Warning);
        assert_eq!(rules.chunk_straddle.severity, Severity::Info);
        assert_eq!(rules.expression_overload.max_tags, 5);
        assert_eq!(rules.expression_incoherent.severity, Severity::Info);
        assert!(
            rules
                .expression_incoherent
                .pairs
                .contains(&("wide-eyed".to_string(), ":d".to_string()))
        );
    }

    #[test]
    fn ルールファイルが欠けていると起動エラー() {
        let dir = tempfile::tempdir().unwrap();
        let err = RuleSet::load(dir.path()).unwrap_err();
        assert!(matches!(err, RuleError::Io { .. }));
    }

    #[test]
    fn 辞書値は正準形へ正規化される() {
        // 判定は正準名どうしのため、underscore・大文字の混入は load 時に吸収する
        let dir = tempfile::tempdir().unwrap();
        for name in RULE_FILES {
            std::fs::copy(rules_dir().join(name), dir.path().join(name)).unwrap();
        }
        std::fs::write(
            dir.path().join("dialect-mix.yaml"),
            "rule: dialect-mix\nseverity: error\nparams:\n  applies_to_arch: [illustrious]\n  markers: [Score_9]\n",
        )
        .unwrap();
        let rules = RuleSet::load(dir.path()).unwrap();
        assert_eq!(rules.dialect_mix.markers, ["score 9"]);
    }

    #[test]
    fn ruleフィールドとファイル名の不一致はエラー() {
        let dir = tempfile::tempdir().unwrap();
        for name in RULE_FILES {
            let src = rules_dir().join(name);
            std::fs::copy(&src, dir.path().join(name)).unwrap();
        }
        std::fs::write(
            dir.path().join("token-overflow.yaml"),
            "rule: overweight\nseverity: warning\n",
        )
        .unwrap();
        let err = RuleSet::load(dir.path()).unwrap_err();
        assert!(matches!(err, RuleError::NameMismatch { .. }));
    }
}
