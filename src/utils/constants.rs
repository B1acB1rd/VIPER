use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;

// ============================================================
// Solana Program IDs
// ============================================================

/// Raydium AMM V4 Program ID
pub const RAYDIUM_AMM_V4: &str = "675kPX9MHTjS2zt1qfr1NYHuzeLXfQM9H24wFSUt1Mp8";

/// Raydium AMM Authority (PDA)
pub const RAYDIUM_AUTHORITY: &str = "5Q544fKrFoe6tsEbD7S8EmxGTJYAKtTVhAW5Q5pge4j1";

/// Raydium OpenBook Market Program
pub const OPENBOOK_MARKET: &str = "srmqPvymJeFKQ4zGQed1GFppgkRHL9kaELCbyksJtPX";

/// Wrapped SOL Mint
pub const WSOL_MINT: &str = "So11111111111111111111111111111111111111112";

/// SPL Token Program
pub const TOKEN_PROGRAM: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";

/// Associated Token Program
pub const ASSOCIATED_TOKEN_PROGRAM: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";

/// System Program
pub const SYSTEM_PROGRAM: &str = "11111111111111111111111111111111";

/// Solana Compute Budget Program
pub const COMPUTE_BUDGET_PROGRAM: &str = "ComputeBudget111111111111111111111111111111";

/// Burn address for LP tokens (common)
pub const BURN_ADDRESS: &str = "1nc1nerator11111111111111111111111111111111";

// ============================================================
// Jito
// ============================================================

/// Jito tip accounts (validators rotate through these)
pub const JITO_TIP_ACCOUNTS: &[&str] = &[
    "96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5",
    "HFqU5x63VTqvQss8hp11i4bVqkfRtQ7NmXwkiNPLAKw4",
    "Cw8CFyM9FkoMi7K7Crf6HNQqf4uEMzpKw6QNghXLvLkY",
    "ADaUMid9yfUytqMBgopwjb2DTLSLEdPDPZ4WjNRSRBaF",
    "DfXygSm4jCyNCybVYYK6DwvWqjKee8pbDmJGcLWNDXjh",
    "ADuUkR4vqLUMWXxW9gh6D6L8pMSawimctcNZ5pGwDcEt",
    "DttWaMuVvTiduZRnguLF7jNxTgiMBZ1hyAumKUiL2KRL",
    "3AVi9Tg9Uo68tJfuvoKvqKNWKkS5Dg4Y2Y5p1YVWcLaB",
];

// ============================================================
// RugCheck API
// ============================================================

pub const RUGCHECK_API_BASE: &str = "https://api.rugcheck.xyz/v1";

// ============================================================
// Raydium AMM V4 Account Layout
// ============================================================

/// Size of a Raydium AMM V4 pool account in bytes
pub const RAYDIUM_AMM_V4_ACCOUNT_SIZE: usize = 752;

/// Offsets within the Raydium AMM V4 account data
pub mod amm_offsets {
    /// Status field offset
    pub const STATUS: usize = 0;
    /// Base mint (token) offset
    pub const BASE_MINT: usize = 232;
    /// Quote mint (SOL/USDC) offset
    pub const QUOTE_MINT: usize = 264;
    /// LP mint offset
    pub const LP_MINT: usize = 296;
    /// Base vault offset
    pub const BASE_VAULT: usize = 328;
    /// Quote vault offset
    pub const QUOTE_VAULT: usize = 360;
    /// AMM open orders offset
    pub const OPEN_ORDERS: usize = 136;
    /// AMM target orders offset
    pub const TARGET_ORDERS: usize = 168;
    /// Market program ID offset
    pub const MARKET_PROGRAM: usize = 392;
    /// Market ID offset
    pub const MARKET: usize = 424;
}

// ============================================================
// Helper functions
// ============================================================

/// Parse a pubkey from a string constant, panicking on invalid input.
pub fn pubkey(s: &str) -> Pubkey {
    Pubkey::from_str(s).expect("Invalid pubkey constant")
}

/// Get a random Jito tip account
pub fn random_jito_tip_account() -> Pubkey {
    use std::time::{SystemTime, UNIX_EPOCH};
    let idx = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .subsec_nanos() as usize
        % JITO_TIP_ACCOUNTS.len();
    pubkey(JITO_TIP_ACCOUNTS[idx])
}
