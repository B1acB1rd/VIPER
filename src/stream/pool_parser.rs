use crate::utils::constants::{self, RAYDIUM_AMM_V4_ACCOUNT_SIZE, amm_offsets};
use anyhow::{Context, Result};
use solana_sdk::pubkey::Pubkey;
use std::time::Instant;

use super::NewPool;

/// Parse raw Raydium AMM V4 account data (752 bytes) into a NewPool struct.
///
/// The AMM V4 layout stores pubkeys at fixed offsets. Each pubkey is 32 bytes.
pub fn parse_amm_account(amm_id: Pubkey, data: &[u8]) -> Result<NewPool> {
    anyhow::ensure!(
        data.len() >= RAYDIUM_AMM_V4_ACCOUNT_SIZE,
        "Account data too small: {} bytes (expected >= {})",
        data.len(),
        RAYDIUM_AMM_V4_ACCOUNT_SIZE
    );

    let base_mint = read_pubkey(data, amm_offsets::BASE_MINT)?;
    let quote_mint = read_pubkey(data, amm_offsets::QUOTE_MINT)?;
    let lp_mint = read_pubkey(data, amm_offsets::LP_MINT)?;
    let base_vault = read_pubkey(data, amm_offsets::BASE_VAULT)?;
    let quote_vault = read_pubkey(data, amm_offsets::QUOTE_VAULT)?;
    let open_orders = read_pubkey(data, amm_offsets::OPEN_ORDERS)?;
    let market_program = read_pubkey(data, amm_offsets::MARKET_PROGRAM)?;
    let market = read_pubkey(data, amm_offsets::MARKET)?;

    // Only interested in SOL-paired pools
    let wsol = constants::pubkey(constants::WSOL_MINT);
    anyhow::ensure!(
        quote_mint == wsol,
        "Not a SOL-paired pool (quote_mint: {})",
        quote_mint
    );

    Ok(NewPool {
        amm_id,
        base_mint,
        quote_mint,
        lp_mint,
        base_vault,
        quote_vault,
        open_orders,
        market_program,
        market,
        detected_at: Instant::now(),
        tx_signature: None,
    })
}

/// Extract a token mint address from Raydium `initialize2` log messages.
/// 
/// Raydium logs contain the pool address when a new pool is initialized.
/// Log format typically includes: "initialize2: <amm_id>"
pub fn extract_pool_from_logs(logs: &[String]) -> Option<String> {
    for log in logs {
        // Raydium AMM V4 emits logs like "ray_log: ..." or "initialize2"
        if log.contains("initialize2") || log.contains("init_pc_amount") {
            // The pool ID is usually in the transaction's account keys,
            // not directly in log text. We use this as a signal to fetch
            // the full transaction and parse accounts.
            return Some(log.clone());
        }
    }
    None
}

/// Read a 32-byte Pubkey from a byte slice at the given offset
fn read_pubkey(data: &[u8], offset: usize) -> Result<Pubkey> {
    let end = offset + 32;
    anyhow::ensure!(
        data.len() >= end,
        "Cannot read pubkey at offset {}: data too short",
        offset
    );
    let bytes: [u8; 32] = data[offset..end]
        .try_into()
        .context("Failed to convert 32 bytes to pubkey")?;
    Ok(Pubkey::new_from_array(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_pubkey() {
        let mut data = vec![0u8; 300];
        // Place a known pubkey at offset 232 (BASE_MINT)
        let expected = solana_sdk::pubkey::Pubkey::new_unique();
        data[232..264].copy_from_slice(expected.as_ref());

        let result = read_pubkey(&data, 232).unwrap();
        assert_eq!(result, expected);
    }
}
