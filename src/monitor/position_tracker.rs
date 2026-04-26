use solana_sdk::pubkey::Pubkey;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;
use tracing::info;

/// A single open trading position
#[derive(Debug, Clone)]
pub struct Position {
    pub id: String,
    pub token_mint: Pubkey,
    pub amm_id: Pubkey,
    pub entry_price_sol: f64,
    pub amount_tokens: f64,
    pub amount_sol_invested: f64,
    pub current_price_sol: f64,
    pub unrealized_pnl: f64,
    pub unrealized_pnl_pct: f64,
    pub safety_score: u8,
    pub opened_at: Instant,
    pub tp_levels_hit: Vec<f64>,
    pub remaining_pct: f64, // % of original position still held
}

/// Tracks all open positions with real-time PnL
pub struct PositionTracker {
    positions: Arc<RwLock<HashMap<String, Position>>>,
}

impl PositionTracker {
    pub fn new() -> Self {
        Self {
            positions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Add a new position after a successful buy
    pub async fn open_position(
        &self,
        token_mint: Pubkey,
        amm_id: Pubkey,
        amount_sol: f64,
        amount_tokens: f64,
        safety_score: u8,
    ) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let entry_price = if amount_tokens > 0.0 {
            amount_sol / amount_tokens
        } else {
            0.0
        };

        let position = Position {
            id: id.clone(),
            token_mint,
            amm_id,
            entry_price_sol: entry_price,
            amount_tokens,
            amount_sol_invested: amount_sol,
            current_price_sol: entry_price,
            unrealized_pnl: 0.0,
            unrealized_pnl_pct: 0.0,
            safety_score,
            opened_at: Instant::now(),
            tp_levels_hit: vec![],
            remaining_pct: 100.0,
        };

        info!(
            id = %id,
            token = %token_mint,
            sol_invested = format!("{:.4}", amount_sol),
            "Position opened"
        );

        self.positions.write().await.insert(id.clone(), position);
        id
    }

    /// Update a position's current price and PnL
    pub async fn update_price(&self, position_id: &str, current_price_sol: f64) {
        let mut positions = self.positions.write().await;
        if let Some(pos) = positions.get_mut(position_id) {
            pos.current_price_sol = current_price_sol;
            let current_value = pos.amount_tokens * current_price_sol * (pos.remaining_pct / 100.0);
            let invested = pos.amount_sol_invested * (pos.remaining_pct / 100.0);
            pos.unrealized_pnl = current_value - invested;
            pos.unrealized_pnl_pct = if invested > 0.0 {
                ((current_value / invested) - 1.0) * 100.0
            } else {
                0.0
            };
        }
    }

    /// Partially close a position (for take-profit levels)
    pub async fn partial_close(&self, position_id: &str, sell_pct: f64, multiplier: f64) {
        let mut positions = self.positions.write().await;
        if let Some(pos) = positions.get_mut(position_id) {
            pos.remaining_pct -= sell_pct;
            pos.tp_levels_hit.push(multiplier);
            info!(
                id = %position_id,
                sell_pct = sell_pct,
                remaining_pct = pos.remaining_pct,
                multiplier = multiplier,
                "Partial close executed"
            );
        }
    }

    /// Fully close a position
    pub async fn close_position(&self, position_id: &str) -> Option<Position> {
        let pos = self.positions.write().await.remove(position_id);
        if let Some(ref p) = pos {
            info!(
                id = %position_id,
                token = %p.token_mint,
                pnl = format!("{:.4}", p.unrealized_pnl),
                pnl_pct = format!("{:.1}%", p.unrealized_pnl_pct),
                duration_secs = p.opened_at.elapsed().as_secs(),
                "Position closed"
            );
        }
        pos
    }

    /// Get count of open positions
    pub async fn open_count(&self) -> usize {
        self.positions.read().await.len()
    }

    /// Get all open positions (for dashboard)
    pub async fn get_all(&self) -> Vec<Position> {
        self.positions.read().await.values().cloned().collect()
    }

    /// Get a snapshot for serialization (dashboard)
    pub async fn get_snapshot(&self) -> Vec<PositionSnapshot> {
        self.positions
            .read()
            .await
            .values()
            .map(|p| PositionSnapshot {
                id: p.id.clone(),
                token_mint: p.token_mint.to_string(),
                entry_price: p.entry_price_sol,
                current_price: p.current_price_sol,
                amount_sol: p.amount_sol_invested,
                pnl: p.unrealized_pnl,
                pnl_pct: p.unrealized_pnl_pct,
                safety_score: p.safety_score,
                age_secs: p.opened_at.elapsed().as_secs(),
                remaining_pct: p.remaining_pct,
            })
            .collect()
    }
}

/// Serializable position snapshot for the dashboard
#[derive(Debug, Clone, serde::Serialize)]
pub struct PositionSnapshot {
    pub id: String,
    pub token_mint: String,
    pub entry_price: f64,
    pub current_price: f64,
    pub amount_sol: f64,
    pub pnl: f64,
    pub pnl_pct: f64,
    pub safety_score: u8,
    pub age_secs: u64,
    pub remaining_pct: f64,
}
