use anyhow::{Context, Result};
use solana_client::nonblocking::pubsub_client::PubsubClient;
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_client::rpc_config::{RpcTransactionLogsConfig, RpcTransactionLogsFilter};
use solana_sdk::commitment_config::CommitmentConfig;
use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use crate::config::{EnvConfig, StreamConfig};
use crate::stream::pool_parser;
use crate::utils::constants;

use super::NewPool;

/// WebSocket-based pool listener using Solana's `logsSubscribe`.
/// This is the FREE tier approach — works with Helius free plan.
pub struct WsPoolListener {
    ws_url: String,
    rpc_url: String,
    reconnect_delay_ms: u64,
    max_reconnect_delay_ms: u64,
}

impl WsPoolListener {
    pub fn new(env: &EnvConfig, stream_config: &StreamConfig) -> Self {
        Self {
            ws_url: env.rpc_ws.clone(),
            rpc_url: env.rpc_http.clone(),
            reconnect_delay_ms: stream_config.reconnect_delay_ms,
            max_reconnect_delay_ms: stream_config.max_reconnect_delay_ms,
        }
    }

    /// Start listening for new Raydium pools via WebSocket log subscription.
    /// Automatically reconnects on connection drops.
    pub async fn listen(&self, tx: mpsc::UnboundedSender<NewPool>) -> Result<()> {
        let mut delay = self.reconnect_delay_ms;

        loop {
            info!(url = %self.ws_url, "Connecting to Solana WebSocket...");

            match self.subscribe_and_process(&tx).await {
                Ok(()) => {
                    info!("WebSocket connection closed gracefully");
                    delay = self.reconnect_delay_ms; // Reset delay on clean close
                }
                Err(e) => {
                    error!(error = %e, "WebSocket connection error");
                }
            }

            // Exponential backoff reconnect
            warn!(delay_ms = delay, "Reconnecting in {}ms...", delay);
            tokio::time::sleep(Duration::from_millis(delay)).await;
            delay = (delay * 2).min(self.max_reconnect_delay_ms);
        }
    }

    /// Subscribe to Raydium program logs and process events
    async fn subscribe_and_process(&self, tx: &mpsc::UnboundedSender<NewPool>) -> Result<()> {
        let raydium_program = Pubkey::from_str(constants::RAYDIUM_AMM_V4)
            .context("Invalid Raydium program ID")?;

        // Connect to WebSocket
        let pubsub = PubsubClient::new(&self.ws_url)
            .await
            .context("Failed to connect to Solana WebSocket")?;

        info!("WebSocket connected. Subscribing to Raydium logs...");

        // Subscribe to logs mentioning the Raydium AMM V4 program
        let filter = RpcTransactionLogsFilter::Mentions(vec![raydium_program.to_string()]);
        let config = RpcTransactionLogsConfig {
            commitment: Some(CommitmentConfig::confirmed()),
        };

        let (mut stream, _unsub) = pubsub
            .logs_subscribe(filter, config)
            .await
            .context("Failed to subscribe to Raydium logs")?;

        info!(
            program = %raydium_program,
            "Listening for new Raydium pool creations..."
        );

        // Create RPC client for fetching account data
        let rpc = Arc::new(RpcClient::new(self.rpc_url.clone()));

        // Process incoming log events
        use futures_util::StreamExt;
        while let Some(log_event) = stream.next().await {
            let logs = &log_event.value.logs;
            let signature = &log_event.value.signature;

            // Check if this is a pool initialization event
            if pool_parser::extract_pool_from_logs(logs).is_some() {
                info!(
                    signature = %signature,
                    "Potential new pool detected! Fetching details..."
                );

                // Fetch the transaction to get the pool account
                let rpc_clone = rpc.clone();
                let tx_clone = tx.clone();
                let sig = signature.clone();
                let rpc_url = self.rpc_url.clone();

                // Spawn a task to fetch pool details without blocking the listener
                tokio::spawn(async move {
                    if let Err(e) =
                        fetch_and_emit_pool(&rpc_clone, &sig, &tx_clone, &rpc_url).await
                    {
                        warn!(
                            signature = %sig,
                            error = %e,
                            "Failed to fetch pool details"
                        );
                    }
                });
            }
        }

        Ok(())
    }
}

/// Fetch pool account data from a transaction and emit a NewPool event
async fn fetch_and_emit_pool(
    rpc: &RpcClient,
    signature: &str,
    tx: &mpsc::UnboundedSender<NewPool>,
    _rpc_url: &str,
) -> Result<()> {
    use solana_sdk::signature::Signature;
    use solana_transaction_status::UiTransactionEncoding;
    use solana_client::rpc_config::RpcTransactionConfig;
    use solana_sdk::commitment_config::CommitmentConfig;

    let sig = Signature::from_str(signature).context("Invalid transaction signature")?;

    // Config that supports versioned transactions (v0)
    let tx_config = RpcTransactionConfig {
        encoding: Some(UiTransactionEncoding::Base64),
        commitment: Some(CommitmentConfig::confirmed()),
        max_supported_transaction_version: Some(0),
    };

    // Retry with increasing delays — free-tier RPCs need time to index transactions
    let delays = [500, 1500, 3000, 5000];
    let mut tx_result = None;
    for (attempt, delay_ms) in delays.iter().enumerate() {
        tokio::time::sleep(Duration::from_millis(*delay_ms)).await;

        match rpc.get_transaction_with_config(&sig, tx_config).await {
            Ok(result) => {
                tx_result = Some(result);
                break;
            }
            Err(e) => {
                if attempt < delays.len() - 1 {
                    warn!(
                        attempt = attempt + 1,
                        signature = %signature,
                        "Transaction not yet indexed, retrying..."
                    );
                } else {
                    anyhow::bail!("Failed to fetch transaction after {} attempts: {}", delays.len(), e);
                }
            }
        }
    }
    let tx_result = tx_result.context("Failed to fetch transaction after retries")?;

    // Extract account keys from the transaction
    let meta = tx_result
        .transaction
        .meta
        .as_ref()
        .context("Transaction has no metadata")?;

    // Check for errors — skip failed transactions
    if meta.err.is_some() {
        anyhow::bail!("Transaction failed, skipping");
    }

    // Parse the transaction to find the AMM account
    // The Raydium initialize2 instruction places the AMM account as one of its accounts
    let raydium_program = constants::pubkey(constants::RAYDIUM_AMM_V4);

    // Get account keys from the encoded transaction
    let decoded_tx = tx_result.transaction.transaction.decode();
    let decoded_tx = decoded_tx.context("Failed to decode transaction")?;
    let message = &decoded_tx.message;
    let account_keys = message.static_account_keys();

    // Find which instruction belongs to Raydium and extract the AMM account
    for ix in message.instructions() {
        let program_idx = ix.program_id_index as usize;
        if program_idx < account_keys.len() && account_keys[program_idx] == raydium_program {
            // The first account in a Raydium initialize2 instruction is typically
            // a system account, and the AMM ID is at a specific index.
            // For AMM V4 initialize2, account layout is well-documented.
            if ix.accounts.len() >= 4 {
                let amm_id_idx = ix.accounts[4] as usize;
                if amm_id_idx < account_keys.len() {
                    let amm_id = account_keys[amm_id_idx];

                    // Fetch the AMM account data
                    let account_data = rpc
                        .get_account_data(&amm_id)
                        .await
                        .context("Failed to fetch AMM account data")?;

                    match pool_parser::parse_amm_account(amm_id, &account_data) {
                        Ok(mut pool) => {
                            pool.tx_signature = Some(signature.to_string());
                            info!(
                                amm = %pool.amm_id,
                                base_mint = %pool.base_mint,
                                "New SOL-paired pool confirmed!"
                            );
                            let _ = tx.send(pool);
                        }
                        Err(e) => {
                            warn!(amm = %amm_id, error = %e, "Failed to parse AMM account");
                        }
                    }
                    return Ok(());
                }
            }
        }
    }

    anyhow::bail!("Could not find Raydium AMM account in transaction")
}
