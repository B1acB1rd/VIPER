use crate::filter::SafetyReport;
use tracing::debug;

/// Scoring weights for the composite safety score
const WEIGHT_MINT_REVOKED: u8 = 30;
const WEIGHT_FREEZE_REVOKED: u8 = 20;
const WEIGHT_LP_BURNED: u8 = 25;
const WEIGHT_LIQUIDITY_OK: u8 = 15;
const WEIGHT_RUGCHECK_PASS: u8 = 10;

/// Calculate a composite safety score (0-100) from individual check results.
///
/// Scoring:
/// - Mint authority revoked:     +30 points
/// - Freeze authority revoked:   +20 points
/// - LP tokens burned/locked:    +25 points
/// - Liquidity >= minimum:       +15 points
/// - RugCheck pass (if avail):   +10 points
///
/// Total possible: 100 points
pub fn calculate_score(
    mint_revoked: bool,
    freeze_revoked: bool,
    lp_burned: bool,
    liquidity_ok: bool,
    rugcheck_result: &Option<String>,
) -> u8 {
    let mut score: u8 = 0;

    if mint_revoked {
        score += WEIGHT_MINT_REVOKED;
    }
    if freeze_revoked {
        score += WEIGHT_FREEZE_REVOKED;
    }
    if lp_burned {
        score += WEIGHT_LP_BURNED;
    }
    if liquidity_ok {
        score += WEIGHT_LIQUIDITY_OK;
    }

    // RugCheck scoring
    match rugcheck_result {
        Some(result) if result.starts_with("GOOD") => {
            score += WEIGHT_RUGCHECK_PASS;
        }
        Some(_) => {
            // DANGER or WARNING — no points added
        }
        None => {
            // API unavailable — give partial credit (5 pts) to not penalize free-tier users
            score += WEIGHT_RUGCHECK_PASS / 2;
        }
    }

    debug!(
        score = score,
        mint_revoked = mint_revoked,
        freeze_revoked = freeze_revoked,
        lp_burned = lp_burned,
        liquidity_ok = liquidity_ok,
        "Safety score calculated"
    );

    score
}

/// Determine if a token passes all required filters
pub fn evaluate(
    report: &SafetyReport,
    require_mint_revoked: bool,
    require_freeze_revoked: bool,
    require_lp_burned: bool,
    min_score: u8,
) -> (bool, Vec<String>) {
    let mut reasons = Vec::new();

    if require_mint_revoked && !report.mint_revoked {
        reasons.push("Mint authority NOT revoked — can inflate supply".to_string());
    }
    if require_freeze_revoked && !report.freeze_revoked {
        reasons.push("Freeze authority NOT revoked — can freeze your tokens".to_string());
    }
    if require_lp_burned && !report.lp_burned {
        reasons.push("LP tokens NOT burned — creator can rug liquidity".to_string());
    }
    if !report.liquidity_ok {
        reasons.push(format!(
            "Insufficient liquidity: {:.2} SOL",
            report.liquidity_sol
        ));
    }
    if report.score < min_score {
        reasons.push(format!(
            "Safety score too low: {} (min: {})",
            report.score, min_score
        ));
    }

    let passed = reasons.is_empty();
    (passed, reasons)
}
