use anyhow::Result;
use serde::Deserialize;
use std::time::Duration;
use tracing::{debug, warn};

/// RugCheck API response
#[derive(Debug, Deserialize)]
pub struct RugCheckReport {
    #[serde(rename = "tokenMeta")]
    pub token_meta: Option<TokenMeta>,
    pub risks: Option<Vec<RiskItem>>,
    pub score: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct TokenMeta {
    pub name: Option<String>,
    pub symbol: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RiskItem {
    pub name: String,
    pub level: String,
    pub description: String,
}

/// Query the RugCheck.xyz API for a token risk report.
///
/// Returns the risk level string (e.g., "Good", "Warning", "Danger")
/// or None if the API is unavailable or times out.
///
/// This has a strict timeout to avoid slowing down the pipeline.
pub async fn check_rugcheck(mint: &str, timeout_ms: u64) -> Result<Option<String>> {
    let url = format!(
        "https://api.rugcheck.xyz/v1/tokens/{}/report",
        mint
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(timeout_ms))
        .build()?;

    debug!(mint = mint, "Querying RugCheck API...");

    match client.get(&url).send().await {
        Ok(response) => {
            if response.status().is_success() {
                match response.json::<RugCheckReport>().await {
                    Ok(report) => {
                        let risk_summary = summarize_risks(&report);
                        debug!(
                            mint = mint,
                            risk = %risk_summary,
                            "RugCheck result"
                        );
                        Ok(Some(risk_summary))
                    }
                    Err(e) => {
                        warn!(mint = mint, error = %e, "Failed to parse RugCheck response");
                        Ok(None)
                    }
                }
            } else {
                warn!(
                    mint = mint,
                    status = %response.status(),
                    "RugCheck API returned non-200"
                );
                Ok(None)
            }
        }
        Err(e) => {
            if e.is_timeout() {
                debug!(mint = mint, "RugCheck API timed out (proceeding without)");
            } else {
                warn!(mint = mint, error = %e, "RugCheck API error");
            }
            Ok(None)
        }
    }
}

/// Summarize risks into a simple pass/fail string
fn summarize_risks(report: &RugCheckReport) -> String {
    if let Some(risks) = &report.risks {
        let danger_count = risks.iter().filter(|r| r.level == "danger").count();
        let warning_count = risks.iter().filter(|r| r.level == "warn").count();

        if danger_count > 0 {
            format!("DANGER({} critical risks)", danger_count)
        } else if warning_count > 2 {
            format!("WARNING({} warnings)", warning_count)
        } else {
            "GOOD".to_string()
        }
    } else {
        "UNKNOWN".to_string()
    }
}
