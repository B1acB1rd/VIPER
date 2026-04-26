use anyhow::Result;
use solana_client::nonblocking::rpc_client::RpcClient;
use std::sync::Arc;
use tracing::{info, warn};

use crate::config::FilterConfig;
use crate::stream::NewPool;

use super::freeze_authority;
use super::liquidity;
use super::mint_authority;
use super::rugcheck_api;
use super::scoring;
use super::SafetyReport;

/// Run all safety checks on a newly detected pool.
///
/// Checks are executed **concurrently** via tokio::join! to minimize latency.
/// Target: < 30ms for on-chain checks (RugCheck may add up to 500ms but is non-blocking).
pub async fn run_safety_checks(
    rpc: &Arc<RpcClient>,
    pool: &NewPool,
    config: &FilterConfig,
) -> Result<SafetyReport> {
    let token_mint = pool.base_mint;
    let mint_str = token_mint.to_string();

    info!(
        token = %mint_str,
        "🔍 Running safety checks..."
    );

    // Run all checks concurrently
    let (mint_result, freeze_result, liquidity_result, rugcheck_result) = tokio::join!(
        mint_authority::check_mint_authority(rpc, &token_mint),
        freeze_authority::check_freeze_authority(rpc, &token_mint),
        liquidity::check_liquidity(rpc, &pool.quote_vault, &pool.lp_mint, config.min_liquidity_sol),
        rugcheck_api::check_rugcheck(&mint_str, config.rugcheck_timeout_ms),
    );

    // Extract results, defaulting to unsafe on error
    let mint_revoked = mint_result.unwrap_or_else(|e| {
        warn!(error = %e, "Mint authority check failed, assuming active");
        false
    });

    let freeze_revoked = freeze_result.unwrap_or_else(|e| {
        warn!(error = %e, "Freeze authority check failed, assuming active");
        false
    });

    let liq_info = liquidity_result.unwrap_or_else(|e| {
        warn!(error = %e, "Liquidity check failed, assuming insufficient");
        liquidity::LiquidityInfo {
            sol_amount: 0.0,
            lp_burned: false,
        }
    });

    let rugcheck_score = rugcheck_result.unwrap_or_else(|e| {
        warn!(error = %e, "RugCheck API call failed");
        None
    });

    let liquidity_ok = liq_info.sol_amount >= config.min_liquidity_sol;

    // Calculate composite score
    let score = scoring::calculate_score(
        mint_revoked,
        freeze_revoked,
        liq_info.lp_burned,
        liquidity_ok,
        &rugcheck_score,
    );

    // Evaluate pass/fail
    let (passed, fail_reasons) = scoring::evaluate(
        &SafetyReport {
            score,
            mint_revoked,
            freeze_revoked,
            lp_burned: liq_info.lp_burned,
            liquidity_ok,
            liquidity_sol: liq_info.sol_amount,
            rugcheck_score: rugcheck_score.clone(),
            passed: true, // temporary
            fail_reasons: vec![],
        },
        config.require_mint_revoked,
        config.require_freeze_revoked,
        config.require_lp_burned,
        config.min_safety_score,
    );

    let report = SafetyReport {
        score,
        mint_revoked,
        freeze_revoked,
        lp_burned: liq_info.lp_burned,
        liquidity_ok,
        liquidity_sol: liq_info.sol_amount,
        rugcheck_score,
        passed,
        fail_reasons: fail_reasons.clone(),
    };

    if passed {
        info!(
            token = %mint_str,
            score = score,
            liquidity_sol = liq_info.sol_amount,
            "Token PASSED safety checks"
        );
    } else {
        warn!(
            token = %mint_str,
            score = score,
            reasons = ?fail_reasons,
            "🚫 Token FAILED safety checks"
        );
    }

    Ok(report)
}
