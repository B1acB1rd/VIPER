#![allow(dead_code)]
#![allow(deprecated)]

mod config;
mod dashboard;
mod engine;
mod filter;
mod monitor;
mod stream;
mod utils;

use anyhow::{Context, Result};
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_sdk::commitment_config::CommitmentConfig;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};
use tracing::{error, info, warn};

use crate::config::{AppConfig, EnvConfig};
use crate::engine::jito_bundle::JitoBundler;
use crate::engine::swap_builder;
use crate::engine::tx_sender::DirectSender;
use crate::filter::safety;
use crate::monitor::position_tracker::PositionTracker;
use crate::monitor::trade_db::{TradeDb, TradeRecord};
use crate::monitor::wallet::WalletManager;
use crate::stream::ws_listener::WsPoolListener;
use crate::stream::NewPool;
use crate::utils::timing::PipelineTimer;

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    print_banner();

    // Load configuration
    let app_config = AppConfig::load("config/strategy.yaml")
        .context("Failed to load strategy.yaml")?;
    let env_config = EnvConfig::load()
        .context("Failed to load environment config")?;

    info!("Strategy loaded successfully");
    info!(
        mode = if app_config.paper_trading.enabled { "PAPER" } else { "LIVE" },
        stream = %app_config.stream.mode,
        max_buy = app_config.risk.max_buy_amount_sol,
        min_score = app_config.filters.min_safety_score,
        " Configuration"
    );

    if app_config.paper_trading.enabled {
        warn!("PAPER TRADING MODE — No real transactions will be executed");
    }

    // Initialize wallet
    let wallet = WalletManager::from_base58(&env_config.wallet_private_key)
        .context("Failed to load wallet")?;

    // Initialize RPC client
    let rpc = Arc::new(RpcClient::new_with_commitment(
        env_config.rpc_http.clone(),
        CommitmentConfig::processed(), // Fastest commitment for sniping
    ));

    // Log wallet status
    wallet.log_status(&rpc, app_config.paper_trading.enabled).await;

    // Initialize components
    let positions = Arc::new(PositionTracker::new());
    let trade_db = Arc::new(TradeDb::new("trades.db")
        .context("Failed to initialize trade database")?);
    let jito = JitoBundler::new(&env_config.jito_block_engine, app_config.execution.jito_tip_lamports);
    let direct_sender = DirectSender::new(3);

    // Dashboard event broadcast channel
    let (event_tx, _) = broadcast::channel::<String>(1024);

    // Pool detection channel
    let (pool_tx, mut pool_rx) = mpsc::unbounded_channel::<NewPool>();

    // Start dashboard server
    let dash_positions = positions.clone();
    let dash_trade_db = trade_db.clone();
    let dash_event_tx = event_tx.clone();
    let dash_port = env_config.dashboard_port;
    tokio::spawn(async move {
        if let Err(e) = dashboard::server::start_dashboard(
            dash_port,
            dash_positions,
            dash_trade_db,
            dash_event_tx,
        )
        .await
        {
            error!(error = %e, "Dashboard server failed");
        }
    });

    // Start pool listener
    let listener = WsPoolListener::new(&env_config, &app_config.stream);
    let pool_tx_clone = pool_tx.clone();
    tokio::spawn(async move {
        if let Err(e) = listener.listen(pool_tx_clone).await {
            error!(error = %e, "Pool listener fatal error");
        }
    });

    info!("Viper Sniper is LIVE! Waiting for new pools...");

    // ============================================================
    // Main Pipeline Loop
    // ============================================================
    while let Some(pool) = pool_rx.recv().await {
        let mut timer = PipelineTimer::new();
        timer.mark_detected();

        let token_mint = pool.base_mint.to_string();
        info!(
            token = %token_mint,
            amm = %pool.amm_id,
            "New pool received — starting pipeline"
        );

        // Broadcast to dashboard
        let _ = event_tx.send(serde_json::json!({
            "type": "new_pool",
            "data": { "token_mint": token_mint, "amm_id": pool.amm_id.to_string() }
        }).to_string());

        // Check position limits
        let open_count = positions.open_count().await;
        if open_count >= app_config.risk.max_concurrent_positions as usize {
            warn!(
                open = open_count,
                max = app_config.risk.max_concurrent_positions,
                " Max concurrent positions reached, skipping"
            );
            continue;
        }

        // --- Layer 2: Safety Filter ---
        let safety_report = match safety::run_safety_checks(&rpc, &pool, &app_config.filters).await {
            Ok(report) => report,
            Err(e) => {
                warn!(token = %token_mint, error = %e, "Safety check error, skipping");
                continue;
            }
        };
        timer.mark_filtered();

        if !safety_report.passed {
            let _ = event_tx.send(serde_json::json!({
                "type": "safety_failed",
                "data": {
                    "token_mint": token_mint,
                    "score": safety_report.score,
                    "reason": safety_report.fail_reasons.first().unwrap_or(&"Unknown".to_string())
                }
            }).to_string());
            timer.log_summary(&token_mint);
            continue;
        }

        let _ = event_tx.send(serde_json::json!({
            "type": "safety_passed",
            "data": {
                "token_mint": token_mint,
                "score": safety_report.score,
                "liquidity_sol": safety_report.liquidity_sol
            }
        }).to_string());

        // --- Layer 3: Decision ---
        let buy_amount_sol = app_config.risk.max_buy_amount_sol;
        let buy_amount_lamports = (buy_amount_sol * 1_000_000_000.0) as u64;
        timer.mark_decided();

        // --- Paper Trading Check ---
        if app_config.paper_trading.enabled {
            info!(
                token = %token_mint,
                amount_sol = buy_amount_sol,
                score = safety_report.score,
                "PAPER TRADE — Would buy"
            );

            // Log paper trade
            let trade = TradeRecord {
                id: uuid::Uuid::new_v4().to_string(),
                token_mint: token_mint.clone(),
                pool_address: pool.amm_id.to_string(),
                action: "buy".to_string(),
                amount_sol: buy_amount_sol,
                amount_tokens: 0.0,
                price_sol: 0.0,
                safety_score: safety_report.score,
                pnl: None,
                tx_signature: None,
                timestamp: chrono::Utc::now().to_rfc3339(),
                is_paper: true,
            };
            let _ = trade_db.insert_trade(&trade);

            let _ = event_tx.send(serde_json::json!({
                "type": "trade",
                "data": {
                    "action": "buy",
                    "token_mint": token_mint,
                    "amount_sol": buy_amount_sol,
                    "is_paper": true
                }
            }).to_string());

            timer.mark_tx_built();
            timer.mark_submitted();
            timer.log_summary(&token_mint);
            continue;
        }

        // --- Layer 3-4: Build & Execute (LIVE MODE) ---
        info!(
            token = %token_mint,
            amount_sol = buy_amount_sol,
            score = safety_report.score,
            "EXECUTING BUY"
        );

        // Fetch market accounts for the swap
        let market_accounts = match swap_builder::fetch_market_accounts(&rpc, &pool.market).await {
            Ok(ma) => ma,
            Err(e) => {
                error!(token = %token_mint, error = %e, "Failed to fetch market accounts");
                continue;
            }
        };

        // Build swap instructions
        let mut instructions = match swap_builder::build_swap_instructions(
            &pool,
            &wallet.pubkey(),
            buy_amount_lamports,
            &app_config.execution,
        ) {
            Ok(ixs) => ixs,
            Err(e) => {
                error!(token = %token_mint, error = %e, "Failed to build swap instructions");
                continue;
            }
        };

        // Fill in market accounts
        swap_builder::finalize_swap_instruction(&mut instructions, &market_accounts);
        timer.mark_tx_built();

        // Execute via Jito or direct RPC
        let tx_result = if app_config.execution.use_jito {
            let blockhash = rpc.get_latest_blockhash().await
                .context("Failed to fetch blockhash");

            match blockhash {
                Ok(hash) => {
                    jito.send_and_confirm(instructions, wallet.keypair(), hash).await
                        .map(|id| id)
                }
                Err(e) => Err(e)
            }
        } else {
            direct_sender
                .send_and_confirm(&rpc, instructions, wallet.keypair())
                .await
                .map(|sig| sig.to_string())
        };
        timer.mark_submitted();

        match tx_result {
            Ok(sig) => {
                info!(
                    token = %token_mint,
                    signature = %sig,
                    "BUY EXECUTED SUCCESSFULLY"
                );

                // Track position
                let pos_id = positions
                    .open_position(
                        pool.base_mint,
                        pool.amm_id,
                        buy_amount_sol,
                        0.0, // We don't know exact tokens received yet
                        safety_report.score,
                    )
                    .await;

                // Log trade
                let trade = TradeRecord {
                    id: pos_id,
                    token_mint: token_mint.clone(),
                    pool_address: pool.amm_id.to_string(),
                    action: "buy".to_string(),
                    amount_sol: buy_amount_sol,
                    amount_tokens: 0.0,
                    price_sol: 0.0,
                    safety_score: safety_report.score,
                    pnl: None,
                    tx_signature: Some(sig.clone()),
                    timestamp: chrono::Utc::now().to_rfc3339(),
                    is_paper: false,
                };
                let _ = trade_db.insert_trade(&trade);

                let _ = event_tx.send(serde_json::json!({
                    "type": "trade",
                    "data": {
                        "action": "buy",
                        "token_mint": token_mint,
                        "amount_sol": buy_amount_sol,
                        "tx_signature": sig,
                        "is_paper": false
                    }
                }).to_string());
            }
            Err(e) => {
                error!(
                    token = %token_mint,
                    error = %e,
                    "BUY FAILED"
                );
            }
        }

        timer.log_summary(&token_mint);
    }

    Ok(())
}

fn print_banner() {
    println!(r#"
    ╔══════════════════════════════════════════╗
    ║                                          ║
    ║   VIPER SNIPER v{}            ║
    ║   Solana Memecoin Sniper Bot             ║
    ║                                          ║
    ║   Rust-powered · Sub-200ms cycles     ║
    ║    Safety filters · Jito MEV protect  ║
    ║                                          ║
    ╚══════════════════════════════════════════╝
    "#, env!("CARGO_PKG_VERSION"));
}
