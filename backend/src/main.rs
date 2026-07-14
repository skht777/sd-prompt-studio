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

    /// user.sqlite のパス (レシピ等のユーザーデータ。無ければ起動時に作成)
    #[arg(long, env = "USER_DB_PATH", default_value = "../data/user.sqlite")]
    user_db: std::path::PathBuf,
}

/// 起動時ロードするプリセット・静的シードをまとめて読み込む(不正 YAML は起動エラー — 機能の
/// 中核のため縮退しない)。`main` の行数を抑えるための抽出(defaults 追加で `too_many_lines` 超過)
struct Seeds {
    presets: PresetRegistry,
    slots: SlotSeeds,
    rules: sd_prompt_studio_backend::services::rules::RuleSet,
    expressions: sd_prompt_studio_backend::services::expressions::ExpressionSeeds,
    styles: sd_prompt_studio_backend::services::styles::StyleSeeds,
    starters: sd_prompt_studio_backend::services::starters::StarterSeeds,
    defaults: sd_prompt_studio_backend::services::defaults::DefaultSeeds,
    templates: sd_prompt_studio_backend::services::templates::TemplateSeeds,
}

fn load_seeds(seeds_dir: &std::path::Path) -> anyhow::Result<Seeds> {
    let presets = PresetRegistry::load(&seeds_dir.join("models"))
        .map_err(|e| anyhow::anyhow!("プリセットのロードに失敗: {e}"))?;
    let slots = SlotSeeds::load(&seeds_dir.join("slots"))
        .map_err(|e| anyhow::anyhow!("静的シードのロードに失敗: {e}"))?;
    let rules = sd_prompt_studio_backend::services::rules::RuleSet::load(&seeds_dir.join("rules"))
        .map_err(|e| anyhow::anyhow!("検証ルールのロードに失敗: {e}"))?;
    let expressions = sd_prompt_studio_backend::services::expressions::ExpressionSeeds::load(
        &seeds_dir.join("expressions"),
    )
    .map_err(|e| anyhow::anyhow!("表情辞書のロードに失敗: {e}"))?;
    let styles =
        sd_prompt_studio_backend::services::styles::StyleSeeds::load(&seeds_dir.join("styles"))
            .map_err(|e| anyhow::anyhow!("画風辞書のロードに失敗: {e}"))?;
    let starters = sd_prompt_studio_backend::services::starters::StarterSeeds::load(
        &seeds_dir.join("starters"),
    )
    .map_err(|e| anyhow::anyhow!("シーンの種のロードに失敗: {e}"))?;
    let defaults = sd_prompt_studio_backend::services::defaults::DefaultSeeds::load(
        &seeds_dir.join("defaults"),
    )
    .map_err(|e| anyhow::anyhow!("定番辞書のロードに失敗: {e}"))?;
    let templates = sd_prompt_studio_backend::services::templates::TemplateSeeds::load(
        &seeds_dir.join("templates"),
    )
    .map_err(|e| anyhow::anyhow!("テンプレのロードに失敗: {e}"))?;
    // target_preset が実在プリセット id かを突合する(不整合は起動エラー — 縮退しない)
    templates
        .validate_against(&presets)
        .map_err(|e| anyhow::anyhow!("テンプレのロードに失敗: {e}"))?;
    Ok(Seeds {
        presets,
        slots,
        rules,
        expressions,
        styles,
        starters,
        defaults,
        templates,
    })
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

    let seeds = load_seeds(&cli.seeds)?;
    tracing::info!("プリセット {} 件をロード", seeds.presets.all().len());

    // user.sqlite はユーザーデータの置き場のため必ず作成する(失敗は起動エラー)
    let user_db = sd_prompt_studio_backend::services::user_db::UserDb::init(&cli.user_db)
        .map_err(|e| anyhow::anyhow!("user.sqlite の初期化に失敗: {e}"))?;
    tracing::info!("user.sqlite: {}", cli.user_db.display());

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
    // タグ語彙(unknown-tag 判定用)。catalog 不在時は空で縮退(ルール側で発火抑止)
    let vocabulary = match catalog.load_tag_vocabulary() {
        Ok(v) => {
            tracing::info!("タグ語彙 {} 件をロード", v.by_popularity.len());
            v
        }
        Err(e) => {
            tracing::warn!("タグ語彙をロードできません({e})。unknown-tag 検証は無効になります");
            sd_prompt_studio_backend::services::catalog::TagVocabulary::default()
        }
    };
    // 共起が空なら起動時に一度だけ知らせる(suggest は空配列で縮退する — m4-design §2)
    match catalog.count_cooccurrence() {
        Ok(0) => {
            tracing::warn!("catalog の cooccurrence が空です(共起サジェストは候補を返しません)");
        }
        Ok(_) => {}
        Err(e) => tracing::warn!("cooccurrence の確認に失敗: {e}"),
    }
    let state = AppState {
        catalog,
        presets: Arc::new(seeds.presets),
        slot_seeds: Arc::new(seeds.slots),
        expressions: Arc::new(seeds.expressions),
        styles: Arc::new(seeds.styles),
        starters: Arc::new(seeds.starters),
        defaults: Arc::new(seeds.defaults),
        templates: Arc::new(seeds.templates),
        aliases: Arc::new(aliases),
        vocabulary: Arc::new(vocabulary),
        rules: Arc::new(seeds.rules),
        user_db,
    };
    let app = sd_prompt_studio_backend::bootstrap::build_app(state);

    let addr = format!("{}:{}", cli.host, cli.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}
