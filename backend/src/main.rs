use std::sync::Arc;

use clap::Parser;
use sd_prompt_studio_backend::services::catalog::Catalog;
use sd_prompt_studio_backend::services::presets::{PresetRegistry, SlotSeeds};
use sd_prompt_studio_backend::state::AppState;

#[derive(Parser)]
#[command(name = "sd-prompt-studio-backend")]
struct Cli {
    /// リッスンするポート
    #[arg(long, default_value_t = 8000)]
    port: u16,

    /// バインドするホスト
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// catalog.sqlite のパス (pipeline で生成)
    #[arg(long, env = "CATALOG_PATH", default_value = "../data/catalog.sqlite")]
    catalog: std::path::PathBuf,

    /// seeds ディレクトリ (モデルプリセット・静的シード)
    #[arg(long, env = "SEEDS_DIR", default_value = "../seeds")]
    seeds: std::path::PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();

    // CLIP tokenizer の vocab 構築(高コスト)を初回リクエスト前に済ませる
    sd_prompt_studio_backend::services::tokens::warmup();

    if !cli.catalog.exists() {
        tracing::warn!(
            "catalog が見つかりません: {}(検索 API は 503 になります。pipeline で生成してください)",
            cli.catalog.display()
        );
    }

    // プリセット・静的シードは起動時ロード(不正 YAML は起動エラー — 機能の中核のため縮退しない)
    let presets = PresetRegistry::load(&cli.seeds.join("models"))
        .map_err(|e| anyhow::anyhow!("プリセットのロードに失敗: {e}"))?;
    let slot_seeds = SlotSeeds::load(&cli.seeds.join("slots"))
        .map_err(|e| anyhow::anyhow!("静的シードのロードに失敗: {e}"))?;
    tracing::info!("プリセット {} 件をロード", presets.all().len());

    let catalog = Catalog::new(cli.catalog);
    // aliases は catalog 由来。catalog 不在時は空マップで縮退(検索 API と同じ縮退方針)
    let aliases = match catalog.load_aliases() {
        Ok(map) => {
            tracing::info!("エイリアス {} 対をロード", map.len());
            map
        }
        Err(e) => {
            tracing::warn!("エイリアスをロードできません({e})。正準化なしで起動します");
            std::collections::HashMap::new()
        }
    };
    let state = AppState {
        catalog,
        presets: Arc::new(presets),
        slot_seeds: Arc::new(slot_seeds),
        aliases: Arc::new(aliases),
    };
    let app = sd_prompt_studio_backend::bootstrap::build_app(state);

    let addr = format!("{}:{}", cli.host, cli.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
