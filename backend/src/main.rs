use clap::Parser;

#[derive(Parser)]
#[command(name = "sd-prompt-studio-backend")]
struct Cli {
    /// リッスンするポート
    #[arg(long, default_value_t = 8000)]
    port: u16,

    /// バインドするホスト
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();
    let app = sd_prompt_studio_backend::bootstrap::build_app();

    let addr = format!("{}:{}", cli.host, cli.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
