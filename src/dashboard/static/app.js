// ============================================================
// VIPER SNIPER — Dashboard Client
// Connects via WebSocket and renders real-time data
// ============================================================

const MAX_FEED_ITEMS = 200;
let ws = null;
let reconnectDelay = 1000;

// ---- WebSocket Connection ----
function connect() {
    const protocol = location.protocol === 'https:' ? 'wss' : 'ws';
    ws = new WebSocket(`${protocol}://${location.host}/ws`);

    ws.onopen = () => {
        setStatus('connected', 'Connected');
        reconnectDelay = 1000;
        fetchInitialData();
    };

    ws.onmessage = (event) => {
        try {
            const msg = JSON.parse(event.data);
            handleEvent(msg);
        } catch (e) {
            console.warn('Failed to parse WS message:', e);
        }
    };

    ws.onclose = () => {
        setStatus('disconnected', 'Disconnected');
        setTimeout(connect, reconnectDelay);
        reconnectDelay = Math.min(reconnectDelay * 2, 30000);
    };

    ws.onerror = () => {
        ws.close();
    };
}

// ---- Status ----
function setStatus(state, text) {
    const el = document.getElementById('connectionStatus');
    el.className = `status-pill ${state}`;
    el.querySelector('.status-text').textContent = text;
}

// ---- Event Handler ----
function handleEvent(msg) {
    switch (msg.type) {
        case 'positions':
            renderPositions(msg.data);
            break;
        case 'new_pool':
            addFeedItem('new-pool', `🆕 New pool: <span class="feed-token">${shorten(msg.data.token_mint)}</span> | Liq: ${msg.data.liquidity || '?'} SOL`);
            break;
        case 'safety_passed':
            addFeedItem('passed', `✅ Passed: <span class="feed-token">${shorten(msg.data.token_mint)}</span> | Score: ${msg.data.score}/100`);
            break;
        case 'safety_failed':
            addFeedItem('failed', `🚫 Failed: <span class="feed-token">${shorten(msg.data.token_mint)}</span> | ${msg.data.reason || 'Did not meet criteria'}`);
            break;
        case 'trade':
            addFeedItem('trade', `${msg.data.action === 'buy' ? '🟢 BUY' : '🔴 SELL'}: <span class="feed-token">${shorten(msg.data.token_mint)}</span> | ${msg.data.amount_sol} SOL`);
            fetchTrades();
            break;
        case 'stats':
            renderStats(msg.data);
            break;
        default:
            addFeedItem('new-pool', `📡 ${msg.type}: ${JSON.stringify(msg.data).substring(0, 80)}`);
    }
}

// ---- Feed ----
function addFeedItem(type, html) {
    const feed = document.getElementById('liveFeed');
    const empty = feed.querySelector('.feed-empty');
    if (empty) empty.remove();

    const item = document.createElement('div');
    item.className = `feed-item ${type}`;

    const now = new Date();
    const time = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
    item.innerHTML = `<span class="feed-time">${time}</span>${html}`;

    feed.insertBefore(item, feed.firstChild);

    // Limit feed size
    while (feed.children.length > MAX_FEED_ITEMS) {
        feed.removeChild(feed.lastChild);
    }
}

// ---- Positions ----
function renderPositions(positions) {
    const body = document.getElementById('positionsBody');
    document.getElementById('statOpenPositions').textContent = positions.length;

    if (!positions.length) {
        body.innerHTML = '<tr class="empty-row"><td colspan="6">No open positions</td></tr>';
        return;
    }

    body.innerHTML = positions.map(p => `
        <tr>
            <td><span class="feed-token">${shorten(p.token_mint)}</span></td>
            <td>${p.entry_price.toFixed(8)}</td>
            <td>${p.current_price.toFixed(8)}</td>
            <td class="${p.pnl >= 0 ? 'pnl-positive' : 'pnl-negative'}">${p.pnl >= 0 ? '+' : ''}${p.pnl.toFixed(4)} (${p.pnl_pct.toFixed(1)}%)</td>
            <td class="${scoreClass(p.safety_score)}">${p.safety_score}</td>
            <td>${formatAge(p.age_secs)}</td>
        </tr>
    `).join('');
}

// ---- Trades ----
function renderTrades(trades) {
    const body = document.getElementById('historyBody');
    if (!trades.length) {
        body.innerHTML = '<tr class="empty-row"><td colspan="7">No trades yet</td></tr>';
        return;
    }

    body.innerHTML = trades.slice(0, 30).map(t => `
        <tr>
            <td>${new Date(t.timestamp).toLocaleTimeString()}</td>
            <td><span class="feed-token">${shorten(t.token_mint)}</span></td>
            <td class="${t.action === 'buy' ? 'action-buy' : 'action-sell'}">${t.action.toUpperCase()}</td>
            <td>${t.amount_sol.toFixed(4)} SOL</td>
            <td class="${(t.pnl || 0) >= 0 ? 'pnl-positive' : 'pnl-negative'}">${t.pnl != null ? (t.pnl >= 0 ? '+' : '') + t.pnl.toFixed(4) : '-'}</td>
            <td class="${scoreClass(t.safety_score)}">${t.safety_score}</td>
            <td>${t.tx_signature ? `<a class="tx-link" href="https://solscan.io/tx/${t.tx_signature}" target="_blank">View</a>` : (t.is_paper ? '📝' : '-')}</td>
        </tr>
    `).join('');
}

// ---- Stats ----
function renderStats(stats) {
    document.getElementById('statTotalTrades').textContent = stats.total_trades;
    document.getElementById('statWinRate').textContent = `${stats.win_rate.toFixed(1)}%`;
    const pnlEl = document.getElementById('statTotalPnl');
    pnlEl.textContent = `${stats.total_pnl >= 0 ? '+' : ''}${stats.total_pnl.toFixed(4)} SOL`;
    pnlEl.className = `stat-value ${stats.total_pnl >= 0 ? 'pnl-positive' : 'pnl-negative'}`;
}

// ---- API Fetchers ----
async function fetchInitialData() {
    fetchPositions();
    fetchTrades();
    fetchStats();
}

async function fetchPositions() {
    try {
        const res = await fetch('/api/positions');
        const data = await res.json();
        renderPositions(data);
    } catch (e) { /* ignore */ }
}

async function fetchTrades() {
    try {
        const res = await fetch('/api/trades');
        const data = await res.json();
        renderTrades(data);
    } catch (e) { /* ignore */ }
}

async function fetchStats() {
    try {
        const res = await fetch('/api/stats');
        const data = await res.json();
        renderStats(data);
    } catch (e) { /* ignore */ }
}

// ---- Helpers ----
function shorten(addr) {
    if (!addr || addr.length < 12) return addr || '???';
    return addr.slice(0, 6) + '...' + addr.slice(-4);
}

function pad(n) {
    return n.toString().padStart(2, '0');
}

function formatAge(secs) {
    if (secs < 60) return `${secs}s`;
    if (secs < 3600) return `${Math.floor(secs / 60)}m`;
    return `${Math.floor(secs / 3600)}h ${Math.floor((secs % 3600) / 60)}m`;
}

function scoreClass(score) {
    if (score >= 70) return 'score-high';
    if (score >= 40) return 'score-mid';
    return 'score-low';
}

// ---- Auto-refresh stats every 10s ----
setInterval(() => {
    fetchPositions();
    fetchStats();
}, 10000);

// ---- Boot ----
connect();
