use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::Path;

/// Top-level application configuration, loaded from strategy.yaml + .env
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub risk: RiskConfig,
    pub filters: FilterConfig,
    pub execution: ExecutionConfig,
    pub exit: ExitConfig,
    pub stream: StreamConfig,
    pub paper_trading: PaperTradingConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RiskConfig {
    pub max_buy_amount_sol: f64,
    pub max_concurrent_positions: u32,
    pub max_portfolio_risk_pct: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FilterConfig {
    pub min_safety_score: u8,
    pub min_liquidity_sol: f64,
    pub require_mint_revoked: bool,
    pub require_freeze_revoked: bool,
    pub require_lp_burned: bool,
    pub rugcheck_timeout_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecutionConfig {
    pub slippage_bps: u64,
    pub priority_fee_micro_lamports: u64,
    pub compute_unit_limit: u32,
    pub jito_tip_lamports: u64,
    pub use_jito: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExitConfig {
    pub take_profit: Vec<TakeProfitLevel>,
    pub stop_loss_pct: f64,
    pub trailing_stop_pct: f64,
    pub price_check_interval_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TakeProfitLevel {
    pub multiplier: f64,
    pub sell_pct: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StreamConfig {
    pub mode: String,
    pub reconnect_delay_ms: u64,
    pub max_reconnect_delay_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PaperTradingConfig {
    pub enabled: bool,
    pub log_would_buy: bool,
}

/// Environment-sourced secrets (never in YAML)
#[derive(Debug, Clone)]
pub struct EnvConfig {
    pub rpc_http: String,
    pub rpc_ws: String,
    pub grpc_endpoint: Option<String>,
    pub grpc_token: Option<String>,
    pub wallet_private_key: String,
    pub jito_block_engine: String,
    pub dashboard_port: u16,
}

impl AppConfig {
    /// Load strategy configuration from a YAML file
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let content = std::fs::read_to_string(path.as_ref())
            .with_context(|| format!("Failed to read config file: {:?}", path.as_ref()))?;
        let config: AppConfig =
            serde_yaml::from_str(&content).context("Failed to parse strategy.yaml")?;
        config.validate()?;
        Ok(config)
    }

    /// Validate configuration values
    fn validate(&self) -> Result<()> {
        anyhow::ensure!(
            self.risk.max_buy_amount_sol > 0.0,
            "max_buy_amount_sol must be positive"
        );
        anyhow::ensure!(
            self.risk.max_concurrent_positions > 0,
            "max_concurrent_positions must be > 0"
        );
        anyhow::ensure!(
            self.filters.min_safety_score <= 100,
            "min_safety_score must be 0-100"
        );
        anyhow::ensure!(
            self.execution.slippage_bps <= 10000,
            "slippage_bps must be <= 10000"
        );
        anyhow::ensure!(
            self.stream.mode == "websocket" || self.stream.mode == "grpc",
            "stream.mode must be 'websocket' or 'grpc'"
        );
        Ok(())
    }
}

impl EnvConfig {
    /// Load secrets from environment variables (via .env file)
    pub fn load() -> Result<Self> {
        dotenvy::dotenv().ok(); // .env file is optional

        let rpc_http =
            std::env::var("RPC_HTTP").context("RPC_HTTP environment variable is required")?;
        let rpc_ws =
            std::env::var("RPC_WS").context("RPC_WS environment variable is required")?;
        let wallet_private_key = std::env::var("WALLET_PRIVATE_KEY")
            .context("WALLET_PRIVATE_KEY environment variable is required")?;

        let grpc_endpoint = std::env::var("GRPC_ENDPOINT").ok().filter(|s| !s.is_empty());
        let grpc_token = std::env::var("GRPC_TOKEN").ok().filter(|s| !s.is_empty());

        let jito_block_engine = std::env::var("JITO_BLOCK_ENGINE")
            .unwrap_or_else(|_| "https://mainnet.block-engine.jito.wtf/api/v1".to_string());

        let dashboard_port: u16 = std::env::var("DASHBOARD_PORT")
            .unwrap_or_else(|_| "3000".to_string())
            .parse()
            .context("DASHBOARD_PORT must be a valid port number")?;

        Ok(Self {
            rpc_http,
            rpc_ws,
            grpc_endpoint,
            grpc_token,
            wallet_private_key,
            jito_block_engine,
            dashboard_port,
        })
    }
}
