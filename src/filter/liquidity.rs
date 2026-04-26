use anyhow::{Context, Result};
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_sdk::pubkey::Pubkey;
use tracing::debug;

use crate::utils::constants;

/// Liquidity check results
#[derive(Debug, Clone)]
pub struct LiquidityInfo {
    /// SOL in the pool's quote vault (in SOL, not lamports)
    pub sol_amount: f64,
    /// Whether LP tokens appear to be burned
    pub lp_burned: bool,
}

/// Check pool liquidity and LP token burn status.
///
/// - Reads the SOL balance of the quote vault to determine liquidity
/// - Checks if LP tokens are burned (sent to burn/incinerator address)
///
/// Returns liquidity information for scoring.
pub async fn check_liquidity(
    rpc: &RpcClient,
    quote_vault: &Pubkey,
    lp_mint: &Pubkey,
    min_liquidity_sol: f64,
) -> Result<LiquidityInfo> {
    // Check SOL balance in the quote vault
    let vault_balance = rpc
        .get_balance(quote_vault)
        .await
        .context("Failed to fetch quote vault balance")?;

    let sol_amount = vault_balance as f64 / 1_000_000_000.0; // lamports to SOL

    debug!(
        vault = %quote_vault,
        sol_amount = sol_amount,
        min_required = min_liquidity_sol,
        "Pool liquidity check"
    );

    // Check if LP tokens are burned
    let lp_burned = check_lp_burned(rpc, lp_mint).await.unwrap_or(false);

    debug!(
        lp_mint = %lp_mint,
        burned = lp_burned,
        "LP burn check"
    );

    Ok(LiquidityInfo {
        sol_amount,
        lp_burned,
    })
}

/// Check if LP tokens have been burned.
///
/// LP tokens are considered "burned" if:
/// 1. They were sent to a known burn/incinerator address
/// 2. The largest holder of LP tokens is a burn address
///
/// This is a heuristic check — not 100% foolproof but catches most cases.
async fn check_lp_burned(rpc: &RpcClient, lp_mint: &Pubkey) -> Result<bool> {
    use solana_account_decoder::UiAccountEncoding;
    use solana_client::rpc_config::{RpcAccountInfoConfig, RpcProgramAccountsConfig};
    use solana_client::rpc_filter::{Memcmp, MemcmpEncodedBytes, RpcFilterType};

    let burn_address = constants::pubkey(constants::BURN_ADDRESS);
    let token_program = constants::pubkey(constants::TOKEN_PROGRAM);

    // Find the burn address's token account for this LP mint
    // We look for token accounts owned by the burn address that hold this LP mint
    let filters = vec![
        // Token account data size is 165 bytes
        RpcFilterType::DataSize(165),
        // Filter by mint (at offset 0 in token account data)
        RpcFilterType::Memcmp(Memcmp::new(
            0, // mint offset in token account
            MemcmpEncodedBytes::Base58(lp_mint.to_string()),
        )),
        // Filter by owner = burn address (at offset 32)
        RpcFilterType::Memcmp(Memcmp::new(
            32, // owner offset in token account
            MemcmpEncodedBytes::Base58(burn_address.to_string()),
        )),
    ];

    let config = RpcProgramAccountsConfig {
        filters: Some(filters),
        account_config: RpcAccountInfoConfig {
            encoding: Some(UiAccountEncoding::Base64),
            ..Default::default()
        },
        ..Default::default()
    };

    let accounts = rpc
        .get_program_accounts_with_config(&token_program, config)
        .await;

    match accounts {
        Ok(accts) => {
            // If the burn address holds any LP tokens, consider them burned
            let burned = !accts.is_empty();
            if burned {
                debug!(lp_mint = %lp_mint, "LP tokens found at burn address ");
            }
            Ok(burned)
        }
        Err(e) => {
            debug!(error = %e, "LP burn check failed, assuming not burned");
            Ok(false)
        }
    }
}
