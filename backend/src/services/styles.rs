//! 画風の静的シード(seeds/styles/*.yaml。M3 設計 §6)
//!
//! - media/year: `tags:` スキーマ。year はカタログ非実在の学習メタタグ(unknown-tag 免除対象)
//! - `artist_bands`: 効き予測バッジの閾値(strong/moderate)。ハードコード禁止の受け皿

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::services::presets::PresetError;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ArtistBands {
    pub strong: i64,
    pub moderate: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StyleSeeds {
    pub media: Vec<String>,
    pub year: Vec<String>,
    pub bands: ArtistBands,
}

#[derive(Deserialize)]
struct TagFile {
    tags: Vec<String>,
}

#[derive(Deserialize)]
struct BandsFile {
    bands: ArtistBands,
}

impl StyleSeeds {
    pub fn load(dir: &Path) -> Result<Self, PresetError> {
        let read = |name: &str| -> Result<String, PresetError> {
            std::fs::read_to_string(dir.join(name)).map_err(PresetError::Io)
        };
        let parse_tags = |name: &str| -> Result<Vec<String>, PresetError> {
            let f: TagFile =
                serde_norway::from_str(&read(name)?).map_err(|source| PresetError::Parse {
                    file: name.to_string(),
                    source,
                })?;
            Ok(f.tags)
        };
        let bands_file: BandsFile =
            serde_norway::from_str(&read("artist_bands.yaml")?).map_err(|source| {
                PresetError::Parse {
                    file: "artist_bands.yaml".to_string(),
                    source,
                }
            })?;
        let bands = bands_file.bands;
        // strong は moderate より大きい(バッジ判定の順序が崩れると UI が誤表示になる)
        if bands.strong <= bands.moderate {
            return Err(PresetError::InvalidValue {
                file: "artist_bands.yaml".to_string(),
                detail: format!(
                    "strong({}) は moderate({}) より大きいこと",
                    bands.strong, bands.moderate
                ),
            });
        }
        Ok(Self {
            media: parse_tags("media.yaml")?,
            year: parse_tags("year.yaml")?,
            bands,
        })
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use std::path::Path;

    use super::*;

    fn styles_seeds_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../seeds/styles")
    }

    #[test]
    fn 実seedsの画風辞書をロードできる() {
        let dir = styles_seeds_dir();
        let seeds = StyleSeeds::load(&dir).unwrap();
        assert_eq!(seeds.media.len(), 20);
        assert_eq!(seeds.year.len(), 6);
        assert_eq!(seeds.bands.strong, 500);
        assert_eq!(seeds.bands.moderate, 100);
    }

    #[test]
    fn artist_bandsが欠落しているとエラー() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(
            styles_seeds_dir().join("media.yaml"),
            dir.path().join("media.yaml"),
        )
        .unwrap();
        std::fs::copy(
            styles_seeds_dir().join("year.yaml"),
            dir.path().join("year.yaml"),
        )
        .unwrap();
        let err = StyleSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::Io(_)));
    }

    #[test]
    fn strongがmoderate以下だとエラー() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(
            styles_seeds_dir().join("media.yaml"),
            dir.path().join("media.yaml"),
        )
        .unwrap();
        std::fs::copy(
            styles_seeds_dir().join("year.yaml"),
            dir.path().join("year.yaml"),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("artist_bands.yaml"),
            "bands:\n  strong: 100\n  moderate: 100\n",
        )
        .unwrap();
        let err = StyleSeeds::load(dir.path()).unwrap_err();
        assert!(matches!(err, PresetError::InvalidValue { .. }));
    }
}
