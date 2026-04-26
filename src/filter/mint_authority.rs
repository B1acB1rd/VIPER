use anyhow::{Context, Result};
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_sdk::pubkey::Pubkey;
use tracing::debug;

/// Check if a token's mint authority has been revoked.
///
/// A revoked mint authority (set to None) means no one can mint new tokens,
/// protecting against supply inflation rug pulls.
///
/// Returns `true` if mint authority is revoked (safe), `false` if active (dangerous).
pub async fn check_mint_authority(rpc: &RpcClient, token_mint: &Pubkey) -> Result<bool> {
    let account = rpc
        .get_account(token_mint)
        .await
        .context("Failed to fetch token mint account")?;

    let mint_data = &account.data;

    // SPL Token Mint layout:
    // [0..4]   - mint_authority_option (4 bytes, COption<Pubkey>)
    // [4..36]  - mint_authority (32 bytes, Pubkey — only valid if option == 1)
    // [36..44] - supply (8 bytes, u64)
    // [44..45] - decimals (1 byte, u8)
    // [45..49] - is_initialized (1 byte) + freeze_authority_option (4 bytes)
    // ...

    if mint_data.len() < 82 {
        anyhow::bail!("Mint account data too small: {} bytes", mint_data.len());
    }

    // COption: 0 = None (revoked), 1 = Some (active)
    let mint_authority_option = u32::from_le_bytes(
        mint_data[0..4]
            .try_into()
            .context("Failed to read mint_authority_option")?,
    );

    let is_revoked = mint_authority_option == 0;

    debug!(
        mint = %token_mint,
        revoked = is_revoked,
        "Mint authority check"
    );

    Ok(is_revoked)
}
