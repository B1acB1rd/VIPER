use anyhow::{Context, Result};
use solana_sdk::{
    hash::Hash,
    instruction::Instruction,
    message::Message,
    signature::Keypair,
    signer::Signer,
    system_instruction,
    transaction::Transaction,
};
use serde::{Deserialize, Serialize};
use tracing::{debug, error, info, warn};

use crate::utils::constants;

/// Jito bundle submission client.
///
/// Submits transaction bundles to the Jito Block Engine for MEV-protected,
/// priority execution. Bundles are atomic — all transactions succeed or none do.
pub struct JitoBundler {
    block_engine_url: String,
    tip_lamports: u64,
    client: reqwest::Client,
}

#[derive(Serialize)]
struct JitoBundleRequest {
    jsonrpc: String,
    id: u64,
    method: String,
    params: Vec<Vec<String>>,
}

#[derive(Deserialize, Debug)]
struct JitoResponse {
    result: Option<String>,
    error: Option<JitoError>,
}

#[derive(Deserialize, Debug)]
struct JitoError {
    message: String,
    code: Option<i64>,
}

#[derive(Deserialize, Debug)]
struct BundleStatusResponse {
    result: Option<BundleStatusResult>,
}

#[derive(Deserialize, Debug)]
struct BundleStatusResult {
    value: Vec<BundleStatus>,
}

#[derive(Deserialize, Debug)]
struct BundleStatus {
    bundle_id: Option<String>,
    confirmation_status: Option<String>,
    err: Option<serde_json::Value>,
}

impl JitoBundler {
    pub fn new(block_engine_url: &str, tip_lamports: u64) -> Self {
        Self {
            block_engine_url: block_engine_url.trim_end_matches('/').to_string(),
            tip_lamports,
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .expect("Failed to create HTTP client"),
        }
    }

    /// Create and submit a Jito bundle containing the swap transaction + tip.
    ///
    /// Bundle structure:
    /// 1. Swap transaction (buy the token)
    /// 2. Tip transaction (pay the Jito validator)
    ///
    /// Both transactions share the same recent blockhash.
    pub async fn send_bundle(
        &self,
        swap_instructions: Vec<Instruction>,
        payer: &Keypair,
        recent_blockhash: Hash,
    ) -> Result<String> {
        // Build the swap transaction
        let swap_message = Message::new(&swap_instructions, Some(&payer.pubkey()));
        let swap_tx = Transaction::new(&[payer], swap_message, recent_blockhash);

        // Build the tip transaction
        let tip_account = constants::random_jito_tip_account();
        let tip_ix = system_instruction::transfer(&payer.pubkey(), &tip_account, self.tip_lamports);
        let tip_message = Message::new(&[tip_ix], Some(&payer.pubkey()));
        let tip_tx = Transaction::new(&[payer], tip_message, recent_blockhash);

        // Serialize transactions to base58
        let swap_bytes = bincode::serialize(&swap_tx).context("Failed to serialize swap tx")?;
        let tip_bytes = bincode::serialize(&tip_tx).context("Failed to serialize tip tx")?;

        let swap_b58 = bs58::encode(&swap_bytes).into_string();
        let tip_b58 = bs58::encode(&tip_bytes).into_string();

        debug!(
            tip_account = %tip_account,
            tip_lamports = self.tip_lamports,
            "Submitting Jito bundle..."
        );

        // Submit bundle via JSON-RPC
        let bundle_request = JitoBundleRequest {
            jsonrpc: "2.0".to_string(),
            id: 1,
            method: "sendBundle".to_string(),
            params: vec![vec![swap_b58, tip_b58]],
        };

        let url = format!("{}/bundles", self.block_engine_url);

        let response = self
            .client
            .post(&url)
            .json(&bundle_request)
            .send()
            .await
            .context("Failed to send bundle to Jito Block Engine")?;

        let _status = response.status();
        let body = response
            .json::<JitoResponse>()
            .await
            .context("Failed to parse Jito response")?;

        if let Some(error) = body.error {
            error!(
                code = ?error.code,
                message = %error.message,
                "Jito bundle submission failed"
            );
            anyhow::bail!("Jito error: {}", error.message);
        }

        let bundle_id = body.result.unwrap_or_default();
        info!(
            bundle_id = %bundle_id,
            "Jito bundle submitted successfully"
        );

        Ok(bundle_id)
    }

    /// Check the status of a submitted bundle
    pub async fn get_bundle_status(&self, bundle_id: &str) -> Result<Option<String>> {
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getBundleStatuses",
            "params": [[bundle_id]]
        });

        let url = format!("{}/bundles", self.block_engine_url);

        let response = self
            .client
            .post(&url)
            .json(&request)
            .send()
            .await
            .context("Failed to query bundle status")?;

        let body = response
            .json::<BundleStatusResponse>()
            .await
            .context("Failed to parse bundle status response")?;

        if let Some(result) = body.result {
            if let Some(status) = result.value.first() {
                let confirmation = status.confirmation_status.clone();
                debug!(
                    bundle_id = bundle_id,
                    status = ?confirmation,
                    "Bundle status"
                );
                return Ok(confirmation);
            }
        }

        Ok(None)
    }

    /// Submit bundle and wait for confirmation with retries
    pub async fn send_and_confirm(
        &self,
        swap_instructions: Vec<Instruction>,
        payer: &Keypair,
        recent_blockhash: Hash,
    ) -> Result<String> {
        let bundle_id = self
            .send_bundle(swap_instructions, payer, recent_blockhash)
            .await?;

        // Poll for confirmation (max 30 seconds)
        for i in 0..15 {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;

            match self.get_bundle_status(&bundle_id).await {
                Ok(Some(status)) => {
                    if status == "confirmed" || status == "finalized" {
                        info!(
                            bundle_id = %bundle_id,
                            status = %status,
                            "Bundle confirmed!"
                        );
                        return Ok(bundle_id);
                    } else if status == "failed" {
                        warn!(bundle_id = %bundle_id, "Bundle failed");
                        anyhow::bail!("Bundle failed: {}", bundle_id);
                    }
                }
                Ok(None) => {
                    debug!(attempt = i + 1, "Bundle status not yet available...");
                }
                Err(e) => {
                    warn!(error = %e, "Error checking bundle status");
                }
            }
        }

        warn!(bundle_id = %bundle_id, "Bundle confirmation timed out");
        Ok(bundle_id)
    }
}
