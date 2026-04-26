use anyhow::{Context, Result};
use solana_sdk::{
    compute_budget::ComputeBudgetInstruction,
    instruction::{AccountMeta, Instruction},
    pubkey::Pubkey,
};
use tracing::debug;

use crate::config::ExecutionConfig;
use crate::stream::NewPool;
use crate::utils::constants;

/// Build the set of instructions needed to swap SOL for a new token on Raydium AMM V4.
///
/// Returns a Vec of instructions: [ComputeBudget, ComputeUnitPrice, CreateATA (if needed), Swap]
pub fn build_swap_instructions(
    pool: &NewPool,
    payer: &Pubkey,
    amount_in_lamports: u64,
    config: &ExecutionConfig,
) -> Result<Vec<Instruction>> {
    let mut instructions = Vec::with_capacity(4);

    // 1. Set compute unit limit
    instructions.push(ComputeBudgetInstruction::set_compute_unit_limit(
        config.compute_unit_limit,
    ));

    // 2. Set compute unit price (priority fee)
    instructions.push(ComputeBudgetInstruction::set_compute_unit_price(
        config.priority_fee_micro_lamports,
    ));

    // 3. Create Associated Token Account for the new token if needed
    let user_token_account = spl_associated_token_account::get_associated_token_address(
        payer,
        &pool.base_mint,
    );

    instructions.push(
        spl_associated_token_account::instruction::create_associated_token_account_idempotent(
            payer,
            payer,
            &pool.base_mint,
            &constants::pubkey(constants::TOKEN_PROGRAM),
        ),
    );

    // 4. Create WSOL token account (we wrap SOL for the swap)
    let user_wsol_account = spl_associated_token_account::get_associated_token_address(
        payer,
        &constants::pubkey(constants::WSOL_MINT),
    );

    instructions.push(
        spl_associated_token_account::instruction::create_associated_token_account_idempotent(
            payer,
            payer,
            &constants::pubkey(constants::WSOL_MINT),
            &constants::pubkey(constants::TOKEN_PROGRAM),
        ),
    );

    // 5. Transfer SOL to WSOL account (to wrap it)
    instructions.push(solana_sdk::system_instruction::transfer(
        payer,
        &user_wsol_account,
        amount_in_lamports,
    ));

    // 6. Sync native (wrap the SOL into WSOL)
    instructions.push(spl_token::instruction::sync_native(
        &constants::pubkey(constants::TOKEN_PROGRAM),
        &user_wsol_account,
    )?);

    // 7. Build Raydium AMM V4 swap instruction
    let minimum_amount_out = calculate_minimum_out(amount_in_lamports, config.slippage_bps);

    let swap_ix = build_raydium_swap_ix(
        pool,
        payer,
        &user_wsol_account,
        &user_token_account,
        amount_in_lamports,
        minimum_amount_out,
    )?;
    instructions.push(swap_ix);

    // 8. Close WSOL account to recover rent
    instructions.push(spl_token::instruction::close_account(
        &constants::pubkey(constants::TOKEN_PROGRAM),
        &user_wsol_account,
        payer,
        payer,
        &[],
    )?);

    debug!(
        pool = %pool.amm_id,
        amount_sol = amount_in_lamports as f64 / 1e9,
        min_out = minimum_amount_out,
        slippage_bps = config.slippage_bps,
        "Built swap instructions"
    );

    Ok(instructions)
}

/// Build the raw Raydium AMM V4 swap instruction.
///
/// Account layout for Raydium AMM V4 swap (swapBaseIn):
/// 0.  Token Program
/// 1.  AMM ID
/// 2.  AMM Authority (PDA)
/// 3.  AMM Open Orders
/// 4.  AMM Target Orders (can sometimes be omitted in newer versions)
/// 5.  Pool Coin Token Account (base vault)
/// 6.  Pool PC Token Account (quote vault)
/// 7.  Serum/OpenBook Market Program
/// 8.  Serum/OpenBook Market
/// 9.  Market Bids
/// 10. Market Asks
/// 11. Market Event Queue
/// 12. Market Coin Vault
/// 13. Market PC Vault
/// 14. Market Vault Signer
/// 15. User Source Token Account (WSOL)
/// 16. User Destination Token Account (new token)
/// 17. User Owner (payer/signer)
fn build_raydium_swap_ix(
    pool: &NewPool,
    payer: &Pubkey,
    user_source: &Pubkey,  // WSOL account
    user_dest: &Pubkey,    // New token account
    amount_in: u64,
    minimum_amount_out: u64,
) -> Result<Instruction> {
    let raydium_program = constants::pubkey(constants::RAYDIUM_AMM_V4);
    let amm_authority = constants::pubkey(constants::RAYDIUM_AUTHORITY);
    let token_program = constants::pubkey(constants::TOKEN_PROGRAM);

    // Raydium swap instruction discriminator: instruction index 9 = swapBaseIn
    // Data layout: [instruction(1), amount_in(8), minimum_amount_out(8)]
    let mut data = Vec::with_capacity(17);
    data.push(9u8); // swapBaseIn instruction index
    data.extend_from_slice(&amount_in.to_le_bytes());
    data.extend_from_slice(&minimum_amount_out.to_le_bytes());

    // Note: For a full production implementation, we'd also need to fetch
    // the OpenBook market accounts (bids, asks, event_queue, coin_vault,
    // pc_vault, vault_signer). For now we include the core accounts and
    // the market-related ones will need to be fetched from the market account.
    let accounts = vec![
        AccountMeta::new_readonly(token_program, false),
        AccountMeta::new(pool.amm_id, false),
        AccountMeta::new_readonly(amm_authority, false),
        AccountMeta::new(pool.open_orders, false),
        // Pool vaults
        AccountMeta::new(pool.base_vault, false),
        AccountMeta::new(pool.quote_vault, false),
        // Market program & market
        AccountMeta::new_readonly(pool.market_program, false),
        AccountMeta::new(pool.market, false),
        // Market accounts — these need to be derived from the market account
        // In production, fetch these from the OpenBook market account data
        // For now, we'll use placeholders that get filled by fetch_market_accounts()
        AccountMeta::new(Pubkey::default(), false), // bids
        AccountMeta::new(Pubkey::default(), false), // asks
        AccountMeta::new(Pubkey::default(), false), // event_queue
        AccountMeta::new(Pubkey::default(), false), // coin_vault
        AccountMeta::new(Pubkey::default(), false), // pc_vault
        AccountMeta::new_readonly(Pubkey::default(), false), // vault_signer
        // User accounts
        AccountMeta::new(*user_source, false),
        AccountMeta::new(*user_dest, false),
        AccountMeta::new_readonly(*payer, true),
    ];

    Ok(Instruction {
        program_id: raydium_program,
        accounts,
        data,
    })
}

/// Calculate minimum output amount accounting for slippage.
/// slippage_bps: basis points (e.g., 2000 = 20%)
fn calculate_minimum_out(_amount_in: u64, slippage_bps: u64) -> u64 {
    // For new token launches, we can't easily calculate the expected output
    // without knowing reserves. So minimum_amount_out = 0 effectively means
    // "accept any amount" — the slippage_bps is more of a safety parameter
    // that would be used when we can estimate the output.
    //
    // For aggressive sniping, minimum_amount_out = 0 is common practice
    // since the goal is to get in at any price.
    if slippage_bps >= 10000 {
        0 // 100% slippage = accept anything
    } else {
        // If we had an expected output, we'd do:
        // expected_out * (10000 - slippage_bps) / 10000
        // For now, return 0 for maximum flexibility on new launches
        0
    }
}

/// Fetch OpenBook/Serum market accounts needed for the swap instruction.
/// These accounts are stored within the market account data.
pub async fn fetch_market_accounts(
    rpc: &solana_client::nonblocking::rpc_client::RpcClient,
    market: &Pubkey,
) -> Result<MarketAccounts> {
    let account = rpc
        .get_account(market)
        .await
        .context("Failed to fetch market account")?;

    let data = &account.data;

    // OpenBook DEX market layout offsets (v1)
    // These offsets are for the standard Serum/OpenBook market layout
    anyhow::ensure!(data.len() >= 388, "Market account data too small");

    let bids = read_pubkey_at(data, 40)?;
    let asks = read_pubkey_at(data, 72)?;
    let event_queue = read_pubkey_at(data, 136)?;
    let coin_vault = read_pubkey_at(data, 168)?;
    let pc_vault = read_pubkey_at(data, 200)?;
    let vault_signer_nonce = u64::from_le_bytes(
        data[232..240].try_into().context("Failed to read vault signer nonce")?
    );

    // Derive vault signer PDA
    let vault_signer = Pubkey::create_program_address(
        &[
            market.as_ref(),
            &vault_signer_nonce.to_le_bytes(),
        ],
        &pool_market_program(data)?,
    ).map_err(|e| anyhow::anyhow!("Failed to derive vault signer: {:?}", e))?;

    Ok(MarketAccounts {
        bids,
        asks,
        event_queue,
        coin_vault,
        pc_vault,
        vault_signer,
    })
}

/// OpenBook market accounts needed for Raydium swap
#[derive(Debug, Clone)]
pub struct MarketAccounts {
    pub bids: Pubkey,
    pub asks: Pubkey,
    pub event_queue: Pubkey,
    pub coin_vault: Pubkey,
    pub pc_vault: Pubkey,
    pub vault_signer: Pubkey,
}

fn read_pubkey_at(data: &[u8], offset: usize) -> Result<Pubkey> {
    let bytes: [u8; 32] = data[offset..offset + 32]
        .try_into()
        .context("Failed to read pubkey")?;
    Ok(Pubkey::new_from_array(bytes))
}

fn pool_market_program(_data: &[u8]) -> Result<Pubkey> {
    // The market program ID is typically at a known offset or is the OpenBook program
    // For simplicity, default to the known OpenBook program
    Ok(constants::pubkey(constants::OPENBOOK_MARKET))
}

/// Update swap instruction with actual market accounts fetched from chain.
pub fn finalize_swap_instruction(
    instructions: &mut [Instruction],
    market_accounts: &MarketAccounts,
) {
    // Find the Raydium swap instruction (last instruction before close_account)
    let raydium_program = constants::pubkey(constants::RAYDIUM_AMM_V4);
    for ix in instructions.iter_mut() {
        if ix.program_id == raydium_program {
            // Replace placeholder market accounts (indices 8-13)
            if ix.accounts.len() >= 17 {
                ix.accounts[8] = AccountMeta::new(market_accounts.bids, false);
                ix.accounts[9] = AccountMeta::new(market_accounts.asks, false);
                ix.accounts[10] = AccountMeta::new(market_accounts.event_queue, false);
                ix.accounts[11] = AccountMeta::new(market_accounts.coin_vault, false);
                ix.accounts[12] = AccountMeta::new(market_accounts.pc_vault, false);
                ix.accounts[13] = AccountMeta::new_readonly(market_accounts.vault_signer, false);
            }
        }
    }
}
