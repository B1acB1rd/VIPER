use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::{Html, IntoResponse, Json},
    routing::get,
    Router,
};
use std::sync::Arc;
use tokio::sync::broadcast;
use tower_http::services::ServeDir;
use tracing::info;

use crate::monitor::position_tracker::PositionTracker;
use crate::monitor::trade_db::TradeDb;

/// Shared application state for the dashboard
pub struct DashboardState {
    pub positions: Arc<PositionTracker>,
    pub trade_db: Arc<TradeDb>,
    pub event_tx: broadcast::Sender<String>,
}

/// Start the dashboard web server
pub async fn start_dashboard(
    port: u16,
    positions: Arc<PositionTracker>,
    trade_db: Arc<TradeDb>,
    event_tx: broadcast::Sender<String>,
) -> anyhow::Result<()> {
    let state = Arc::new(DashboardState {
        positions,
        trade_db,
        event_tx,
    });

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/ws", get(ws_handler))
        .route("/api/positions", get(positions_handler))
        .route("/api/trades", get(trades_handler))
        .route("/api/stats", get(stats_handler))
        .route("/api/status", get(status_handler))
        .nest_service("/static", ServeDir::new("src/dashboard/static"))
        .with_state(state);

    let addr = format!("0.0.0.0:{}", port);
    info!(address = %addr, "Dashboard starting...");

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    info!(address = %addr, "Dashboard live at http://localhost:{}", port);

    axum::serve(listener, app).await?;
    Ok(())
}

async fn index_handler() -> impl IntoResponse {
    Html(include_str!("static/index.html"))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<DashboardState>>,
) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_ws(socket, state))
}

async fn handle_ws(mut socket: WebSocket, state: Arc<DashboardState>) {
    let mut rx = state.event_tx.subscribe();

    // Send initial snapshot
    if let Ok(positions) = serde_json::to_string(&state.positions.get_snapshot().await) {
        let _ = socket
            .send(Message::Text(format!(r#"{{"type":"positions","data":{}}}"#, positions).into()))
            .await;
    }

    // Stream real-time events
    while let Ok(event) = rx.recv().await {
        if socket.send(Message::Text(event.into())).await.is_err() {
            break; // Client disconnected
        }
    }
}

async fn positions_handler(
    State(state): State<Arc<DashboardState>>,
) -> impl IntoResponse {
    let positions = state.positions.get_snapshot().await;
    Json(positions)
}

async fn trades_handler(
    State(state): State<Arc<DashboardState>>,
) -> impl IntoResponse {
    let trades = state.trade_db.get_recent_trades(50).unwrap_or_default();
    Json(trades)
}

async fn stats_handler(
    State(state): State<Arc<DashboardState>>,
) -> impl IntoResponse {
    let stats = state.trade_db.get_stats().unwrap_or(crate::monitor::trade_db::TradeStats {
        total_trades: 0,
        total_sells: 0,
        profitable_sells: 0,
        win_rate: 0.0,
        total_pnl: 0.0,
    });
    Json(stats)
}

async fn status_handler() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "running",
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_secs": 0,
    }))
}
