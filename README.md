# Viper Sniper 🐍

A blazing-fast, Rust-powered Solana Memecoin Sniper Bot built for Raydium V4 pools. 

Viper Sniper is designed to be fully autonomous, executing sub-200ms cycles from pool detection to transaction submission. It features built-in safety filters (RugCheck integration, authority checks), configurable entry/exit strategies, paper trading mode, and a local real-time dashboard.

---

## ✨ Features

- **⚡ Ultra-Fast Execution:** Written purely in Rust for minimal latency.
- **🛡️ Safety First:** Automatic checks for Mint Authority, Freeze Authority, LP Burn status, and RugCheck.xyz composite scoring before executing any trade.
- **🎯 Smart Exits:** Configurable Take-Profit tiers, Stop-Loss percentages, and Trailing Stops.
- **📝 Paper Trading Mode:** Test your strategies and safety weights against live mainnet data without risking any real SOL.
- **🛡️ Jito MEV Protection:** Integrated Jito Block Engine support to protect your buy/sell transactions from front-running and sandwich attacks.
- **📊 Live Dashboard:** Real-time web interface to monitor open positions, trade history, and bot status.

---

## 🛠️ Prerequisites

Before you can run Viper Sniper, you need to install the following dependencies on your machine:

1. **Rust & Cargo**
   - Install from [rustup.rs](https://rustup.rs/).
2. **OpenSSL**
   - **Windows:** Run `winget install ShiningLight.OpenSSL` in PowerShell.
   - **macOS:** Run `brew install openssl`.
   - **Linux:** Run `sudo apt-get install libssl-dev`.
3. **RPC Node Provider**
   - A [Helius](https://dev.helius.xyz/) API Key (The free tier works great for Paper Trading!).
4. **Dedicated Trading Wallet**
   - Export the Base58 private key of a Phantom/Solflare wallet. 
   - ⚠️ **CRITICAL: NEVER use your main wallet.** Create a dedicated burner wallet just for sniping and only fund it with what you are willing to lose.

---

## 🚀 Installation & Setup

1. **Clone the repository**
   ```bash
   git clone https://github.com/yourusername/viper-sniper.git
   cd viper-sniper
   ```

2. **Configure the Environment**
   - Copy the example environment file:
     ```bash
     cp .env.example .env
     ```
   - Open `.env` and fill in your Helius API key and Wallet Private Key:
     ```env
     RPC_HTTP=https://mainnet.helius-rpc.com/?api-key=YOUR_HELIUS_API_KEY
     RPC_WS=wss://mainnet.helius-rpc.com/?api-key=YOUR_HELIUS_API_KEY
     WALLET_PRIVATE_KEY=your_base58_private_key_here
     ```

3. **Tune your Strategy**
   - Open `config/strategy.yaml` to configure your risk limits, safety filter strictness, and exit strategies.
   - **Note:** `paper_trading: enabled: true` is set by default. Keep this ON until you are comfortable with your configuration.

4. **Build and Run**
   ```bash
   cargo run --release
   ```

5. **Open the Dashboard**
   - Once the bot is running, open your browser and navigate to: `http://localhost:3000`

---

## 🏗️ Architecture

Viper Sniper operates a multi-threaded asynchronous pipeline:
1. **Streamer:** Listens to Solana WebSockets for Raydium AMM V4 `initialize2` events.
2. **Filter Engine:** Concurrently queries on-chain account data (Mint/LP status) and the RugCheck API.
3. **Execution Engine:** If all filters pass, constructs the swap instructions, wraps SOL, and submits the transaction via Jito bundles (or direct RPC fallback).
4. **Monitor Engine:** Tracks the price of active positions and evaluates Take-Profit / Stop-Loss triggers.

---

## ⚠️ Disclaimer

**USE AT YOUR OWN RISK.**
Memecoin sniping is highly volatile and risky. Even with safety filters, tokens can drop 99% in seconds, or developers can find new ways to rug-pull. 

- Start with Paper Trading.
- Never snipe with money you cannot afford to lose.
- The developers of Viper Sniper are not responsible for any financial losses incurred while using this software.

---

## 🤝 Contributing

Contributions, issues, and feature requests are welcome! Feel free to check the issues page if you want to contribute.
