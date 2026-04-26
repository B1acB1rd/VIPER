pub mod pool_parser;
pub mod ws_listener;
// pub mod grpc_listener; // Uncomment when upgrading to paid gRPC tier

use anyhow::Result;
use solana_sdk::pubkey::Pubkey;
use tokio::sync::mpsc;

/// Represents a newly detected Raydium liquidity pool
#[derive(Debug, Clone)]
pub struct NewPool {
    /// The AMM pool account address
    pub amm_id: Pubkey,
    /// The token mint (the new memecoin)
    pub base_mint: Pubkey,
    /// The quote mint (usually WSOL)
    pub quote_mint: Pubkey,
    /// LP token mint
    pub lp_mint: Pubkey,
    /// Token vault (holds the memecoin reserves)
    pub base_vault: Pubkey,
    /// SOL vault (holds the SOL reserves)
    pub quote_vault: Pubkey,
    /// OpenBook market account
    pub open_orders: Pubkey,
    /// Market program ID
    pub market_program: Pubkey,
    /// Market account (OpenBook DEX)
    pub market: Pubkey,
    /// When this pool was detected (monotonic clock)
    pub detected_at: std::time::Instant,
    /// Transaction signature that created the pool (if available)
    pub tx_signature: Option<String>,
}

/// Trait for pool detection backends (WebSocket or gRPC)
#[async_trait::async_trait]
pub trait PoolListener: Send + Sync {
    /// Start listening for new pools, sending them to the channel
    async fn listen(&self, tx: mpsc::UnboundedSender<NewPool>) -> Result<()>;
}
