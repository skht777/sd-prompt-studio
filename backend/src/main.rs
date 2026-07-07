use clap::Parser;
use sd_prompt_studio_backend::services::catalog::Catalog;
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
    let state = AppState {
        catalog: Catalog::new(cli.catalog),
    };
    let app = sd_prompt_studio_backend::bootstrap::build_app(state);

    let addr = format!("{}:{}", cli.host, cli.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
