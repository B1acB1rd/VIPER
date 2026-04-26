use anyhow::{Context, Result};
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_sdk::pubkey::Pubkey;
use tracing::debug;

/// Check if a token's freeze authority has been revoked.
///
/// A revoked freeze authority means no one can freeze token accounts,
/// preventing holders from being locked out of selling.
///
/// Returns `true` if freeze authority is revoked (safe), `false` if active (dangerous).
pub async fn check_freeze_authority(rpc: &RpcClient, token_mint: &Pubkey) -> Result<bool> {
    let account = rpc
        .get_account(token_mint)
        .await
        .context("Failed to fetch token mint account")?;

    let mint_data = &account.data;

    if mint_data.len() < 82 {
        anyhow::bail!("Mint account data too small: {} bytes", mint_data.len());
    }

    // SPL Token Mint layout:
    // Freeze authority COption starts at offset 46
    // [46..50] - freeze_authority_option (4 bytes, COption<Pubkey>)
    // [50..82] - freeze_authority (32 bytes, Pubkey)
    let freeze_authority_option = u32::from_le_bytes(
        mint_data[46..50]
            .try_into()
            .context("Failed to read freeze_authority_option")?,
    );

    let is_revoked = freeze_authority_option == 0;

    debug!(
        mint = %token_mint,
        revoked = is_revoked,
        "Freeze authority check"
    );

    Ok(is_revoked)
}
