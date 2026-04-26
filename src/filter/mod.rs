pub mod freeze_authority;
pub mod liquidity;
pub mod mint_authority;
pub mod rugcheck_api;
pub mod safety;
pub mod scoring;

/// Result of all safety checks for a token
#[derive(Debug, Clone)]
pub struct SafetyReport {
    /// Composite safety score (0-100)
    pub score: u8,
    /// Whether mint authority is revoked (null)
    pub mint_revoked: bool,
    /// Whether freeze authority is revoked (null)
    pub freeze_revoked: bool,
    /// Whether LP tokens are burned
    pub lp_burned: bool,
    /// Whether minimum liquidity threshold is met
    pub liquidity_ok: bool,
    /// SOL amount in the pool's quote vault
    pub liquidity_sol: f64,
    /// External RugCheck score (if available)
    pub rugcheck_score: Option<String>,
    /// Whether the token passed all required filters
    pub passed: bool,
    /// Human-readable reasons for failure (if any)
    pub fail_reasons: Vec<String>,
}
