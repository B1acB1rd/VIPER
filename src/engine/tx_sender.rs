use anyhow::{Context, Result};
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_sdk::{
    commitment_config::CommitmentConfig,
    instruction::Instruction,
    message::Message,
    signature::{Keypair, Signature},
    signer::Signer,
    transaction::Transaction,
};
use std::time::Duration;
use tracing::{debug, info, warn};

/// Fallback transaction sender — direct RPC submission without Jito.
///
/// Used when Jito is unavailable or disabled. Sends transactions with
/// high priority fees directly to the RPC endpoint.
pub struct DirectSender {
    max_retries: u32,
}

impl DirectSender {
    pub fn new(max_retries: u32) -> Self {
        Self { max_retries }
    }

    /// Send a transaction directly via RPC with retry logic.
    pub async fn send_and_confirm(
        &self,
        rpc: &RpcClient,
        instructions: Vec<Instruction>,
        payer: &Keypair,
    ) -> Result<Signature> {
        let recent_blockhash = rpc
            .get_latest_blockhash()
            .await
            .context("Failed to fetch recent blockhash")?;

        let message = Message::new(&instructions, Some(&payer.pubkey()));
        let tx = Transaction::new(&[payer], message, recent_blockhash);

        let mut last_error = None;

        for attempt in 0..self.max_retries {
            debug!(attempt = attempt + 1, "Sending transaction via RPC...");

            match rpc
                .send_transaction_with_config(
                    &tx,
                    solana_client::rpc_config::RpcSendTransactionConfig {
                        skip_preflight: true, // Skip for speed
                        preflight_commitment: Some(CommitmentConfig::processed().commitment),
                        max_retries: Some(0), // We handle retries ourselves
                        ..Default::default()
                    },
                )
                .await
            {
                Ok(signature) => {
                    info!(signature = %signature, "Transaction sent, waiting for confirmation...");

                    // Wait for confirmation
                    match rpc
                        .confirm_transaction_with_spinner(
                            &signature,
                            &recent_blockhash,
                            CommitmentConfig::confirmed(),
                        )
                        .await
                    {
                        Ok(_) => {
                            info!(signature = %signature, "Transaction confirmed!");
                            return Ok(signature);
                        }
                        Err(e) => {
                            warn!(
                                signature = %signature,
                                error = %e,
                                "Transaction confirmation failed"
                            );
                            last_error = Some(e.into());
                        }
                    }
                }
                Err(e) => {
                    warn!(
                        attempt = attempt + 1,
                        error = %e,
                        "Transaction send failed"
                    );
                    last_error = Some(e.into());
                }
            }

            // Brief pause before retry
            if attempt < self.max_retries - 1 {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }

        Err(last_error
            .unwrap_or_else(|| anyhow::anyhow!("All send attempts failed")))
    }
}
