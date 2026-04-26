use anyhow::{Context, Result};
use rusqlite::{params, Connection};
use std::sync::Mutex;
use tracing::info;

/// Trade record for persistence
#[derive(Debug, Clone, serde::Serialize)]
pub struct TradeRecord {
    pub id: String,
    pub token_mint: String,
    pub pool_address: String,
    pub action: String, // "buy" or "sell"
    pub amount_sol: f64,
    pub amount_tokens: f64,
    pub price_sol: f64,
    pub safety_score: u8,
    pub pnl: Option<f64>,
    pub tx_signature: Option<String>,
    pub timestamp: String,
    pub is_paper: bool,
}

/// SQLite-backed trade logger for history and analytics.
pub struct TradeDb {
    conn: Mutex<Connection>,
}

impl TradeDb {
    /// Create a new TradeDb, initializing the database schema.
    pub fn new(path: &str) -> Result<Self> {
        let conn = Connection::open(path).context("Failed to open trade database")?;

        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS trades (
                id TEXT PRIMARY KEY,
                token_mint TEXT NOT NULL,
                pool_address TEXT NOT NULL,
                action TEXT NOT NULL,
                amount_sol REAL NOT NULL,
                amount_tokens REAL NOT NULL,
                price_sol REAL NOT NULL,
                safety_score INTEGER NOT NULL,
                pnl REAL,
                tx_signature TEXT,
                timestamp TEXT NOT NULL,
                is_paper INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_trades_timestamp ON trades(timestamp);
            CREATE INDEX IF NOT EXISTS idx_trades_token ON trades(token_mint);",
        )
        .context("Failed to create trades table")?;

        info!(path = path, "Trade database initialized");

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Record a trade
    pub fn insert_trade(&self, trade: &TradeRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO trades (id, token_mint, pool_address, action, amount_sol, amount_tokens, price_sol, safety_score, pnl, tx_signature, timestamp, is_paper)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                trade.id,
                trade.token_mint,
                trade.pool_address,
                trade.action,
                trade.amount_sol,
                trade.amount_tokens,
                trade.price_sol,
                trade.safety_score,
                trade.pnl,
                trade.tx_signature,
                trade.timestamp,
                trade.is_paper as i32,
            ],
        )
        .context("Failed to insert trade record")?;

        Ok(())
    }

    /// Get recent trades (for dashboard)
    pub fn get_recent_trades(&self, limit: usize) -> Result<Vec<TradeRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, token_mint, pool_address, action, amount_sol, amount_tokens, price_sol, safety_score, pnl, tx_signature, timestamp, is_paper
                 FROM trades ORDER BY timestamp DESC LIMIT ?1",
            )
            .context("Failed to prepare query")?;

        let trades = stmt
            .query_map(params![limit as i64], |row| {
                Ok(TradeRecord {
                    id: row.get(0)?,
                    token_mint: row.get(1)?,
                    pool_address: row.get(2)?,
                    action: row.get(3)?,
                    amount_sol: row.get(4)?,
                    amount_tokens: row.get(5)?,
                    price_sol: row.get(6)?,
                    safety_score: row.get(7)?,
                    pnl: row.get(8)?,
                    tx_signature: row.get(9)?,
                    timestamp: row.get(10)?,
                    is_paper: row.get::<_, i32>(11)? != 0,
                })
            })
            .context("Failed to query trades")?
            .filter_map(|r| r.ok())
            .collect();

        Ok(trades)
    }

    /// Get performance stats
    pub fn get_stats(&self) -> Result<TradeStats> {
        let conn = self.conn.lock().unwrap();

        let total_trades: i64 = conn
            .query_row("SELECT COUNT(*) FROM trades WHERE action = 'buy'", [], |r| r.get(0))
            .unwrap_or(0);

        let profitable: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM trades WHERE action = 'sell' AND pnl > 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);

        let total_pnl: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(pnl), 0) FROM trades WHERE pnl IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);

        let sell_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM trades WHERE action = 'sell'", [], |r| r.get(0))
            .unwrap_or(0);

        let win_rate = if sell_count > 0 {
            (profitable as f64 / sell_count as f64) * 100.0
        } else {
            0.0
        };

        Ok(TradeStats {
            total_trades: total_trades as u64,
            total_sells: sell_count as u64,
            profitable_sells: profitable as u64,
            win_rate,
            total_pnl,
        })
    }
}

/// Aggregate performance statistics
#[derive(Debug, Clone, serde::Serialize)]
pub struct TradeStats {
    pub total_trades: u64,
    pub total_sells: u64,
    pub profitable_sells: u64,
    pub win_rate: f64,
    pub total_pnl: f64,
}
