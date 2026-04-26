use anyhow::{Context, Result};
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_sdk::signature::Keypair;
use solana_sdk::signer::Signer;
use tracing::{info, warn};

/// Wallet manager — handles keypair loading and balance monitoring.
pub struct WalletManager {
    keypair: Keypair,
}

impl WalletManager {
    /// Create a new WalletManager from a base58-encoded private key.
    pub fn from_base58(private_key: &str) -> Result<Self> {
        let bytes = bs58::decode(private_key)
            .into_vec()
            .context("Failed to decode base58 private key")?;

        let keypair = Keypair::from_bytes(&bytes)
            .context("Failed to create keypair from bytes (expected 64 bytes)")?;

        info!(
            pubkey = %keypair.pubkey(),
            "Wallet loaded"
        );

        Ok(Self { keypair })
    }

    /// Get a reference to the keypair
    pub fn keypair(&self) -> &Keypair {
        &self.keypair
    }

    /// Get the public key
    pub fn pubkey(&self) -> solana_sdk::pubkey::Pubkey {
        self.keypair.pubkey()
    }

    /// Check the wallet's SOL balance
    pub async fn get_balance(&self, rpc: &RpcClient) -> Result<f64> {
        let balance = rpc
            .get_balance(&self.keypair.pubkey())
            .await
            .context("Failed to fetch wallet balance")?;

        let sol = balance as f64 / 1_000_000_000.0;
        Ok(sol)
    }

    /// Log wallet status
    pub async fn log_status(&self, rpc: &RpcClient, paper_trading: bool) {
        match self.get_balance(rpc).await {
            Ok(balance) => {
                info!(
                    pubkey = %self.pubkey(),
                    balance_sol = format!("{:.4}", balance),
                    "Wallet status"
                );
                if balance < 0.05 && !paper_trading {
                    warn!(" Low wallet balance! Consider adding more SOL.");
                } else if balance < 0.05 && paper_trading {
                    info!("Paper mode — wallet balance doesn't matter for simulated trades");
                }
            }
            Err(e) => {
                warn!(error = %e, "Failed to check wallet balance");
            }
        }
    }
}
