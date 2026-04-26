use crate::config::ExitConfig;
use crate::monitor::position_tracker::Position;
use tracing::{info, warn};

/// Take-Profit / Stop-Loss evaluation result
#[derive(Debug, Clone)]
pub enum ExitSignal {
    /// No action needed
    Hold,
    /// Sell a percentage at this multiplier
    TakeProfit { sell_pct: f64, multiplier: f64 },
    /// Stop loss triggered — sell everything
    StopLoss,
    /// Trailing stop triggered — sell everything
    TrailingStop,
}

/// Evaluate whether a position should be exited (fully or partially).
///
/// Checks:
/// 1. Stop-loss: if price dropped below threshold from entry
/// 2. Take-profit levels: if price hit a TP multiplier not yet taken
/// 3. Trailing stop: if price dropped from peak after first TP
pub fn evaluate_exit(position: &Position, config: &ExitConfig) -> ExitSignal {
    let price_multiplier = if position.entry_price_sol > 0.0 {
        position.current_price_sol / position.entry_price_sol
    } else {
        1.0
    };

    // 1. Check stop-loss
    let sl_threshold = 1.0 - (config.stop_loss_pct / 100.0);
    if price_multiplier <= sl_threshold {
        warn!(
            token = %position.token_mint,
            multiplier = format!("{:.2}x", price_multiplier),
            threshold = format!("{:.2}x", sl_threshold),
            "STOP LOSS triggered"
        );
        return ExitSignal::StopLoss;
    }

    // 2. Check take-profit levels (ascending)
    for tp_level in &config.take_profit {
        if price_multiplier >= tp_level.multiplier
            && !position.tp_levels_hit.contains(&tp_level.multiplier)
            && position.remaining_pct > 0.0
        {
            info!(
                token = %position.token_mint,
                multiplier = format!("{:.2}x", price_multiplier),
                target = format!("{:.1}x", tp_level.multiplier),
                sell_pct = tp_level.sell_pct,
                "TAKE PROFIT level hit"
            );
            return ExitSignal::TakeProfit {
                sell_pct: tp_level.sell_pct as f64,
                multiplier: tp_level.multiplier,
            };
        }
    }

    // 3. Check trailing stop (only active after first TP is hit)
    if !position.tp_levels_hit.is_empty() && config.trailing_stop_pct > 0.0 {
        // Simple trailing stop: if we've dropped trailing_stop_pct from the highest TP hit
        let highest_tp_hit = position
            .tp_levels_hit
            .iter()
            .cloned()
            .fold(0.0f64, f64::max);

        let trailing_threshold = highest_tp_hit * (1.0 - config.trailing_stop_pct / 100.0);

        if price_multiplier <= trailing_threshold {
            warn!(
                token = %position.token_mint,
                multiplier = format!("{:.2}x", price_multiplier),
                trailing_from = format!("{:.2}x", highest_tp_hit),
                "TRAILING STOP triggered"
            );
            return ExitSignal::TrailingStop;
        }
    }

    ExitSignal::Hold
}
