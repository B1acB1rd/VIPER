use std::time::Instant;
use tracing::info;

/// Tracks latency through the sniper pipeline stages.
#[derive(Debug, Clone)]
pub struct PipelineTimer {
    pub start: Instant,
    pub detection_at: Option<Instant>,
    pub filter_at: Option<Instant>,
    pub decision_at: Option<Instant>,
    pub tx_built_at: Option<Instant>,
    pub submitted_at: Option<Instant>,
}

impl PipelineTimer {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            detection_at: None,
            filter_at: None,
            decision_at: None,
            tx_built_at: None,
            submitted_at: None,
        }
    }

    pub fn mark_detected(&mut self) {
        self.detection_at = Some(Instant::now());
    }

    pub fn mark_filtered(&mut self) {
        self.filter_at = Some(Instant::now());
    }

    pub fn mark_decided(&mut self) {
        self.decision_at = Some(Instant::now());
    }

    pub fn mark_tx_built(&mut self) {
        self.tx_built_at = Some(Instant::now());
    }

    pub fn mark_submitted(&mut self) {
        self.submitted_at = Some(Instant::now());
    }

    /// Log all pipeline stage timings
    pub fn log_summary(&self, token_mint: &str) {
        let detection_ms = self
            .detection_at
            .map(|t| t.duration_since(self.start).as_millis())
            .unwrap_or(0);

        let filter_ms = self
            .filter_at
            .zip(self.detection_at)
            .map(|(f, d)| f.duration_since(d).as_millis())
            .unwrap_or(0);

        let decision_ms = self
            .decision_at
            .zip(self.filter_at)
            .map(|(d, f)| d.duration_since(f).as_millis())
            .unwrap_or(0);

        let tx_build_ms = self
            .tx_built_at
            .zip(self.decision_at)
            .map(|(t, d)| t.duration_since(d).as_millis())
            .unwrap_or(0);

        let submit_ms = self
            .submitted_at
            .zip(self.tx_built_at)
            .map(|(s, t)| s.duration_since(t).as_millis())
            .unwrap_or(0);

        let total_ms = self
            .submitted_at
            .map(|s| s.duration_since(self.start).as_millis())
            .unwrap_or(self.start.elapsed().as_millis());

        info!(
            token = token_mint,
            detection_ms = detection_ms,
            filter_ms = filter_ms,
            decision_ms = decision_ms,
            tx_build_ms = tx_build_ms,
            submit_ms = submit_ms,
            total_ms = total_ms,
            " Pipeline timing"
        );
    }
}

impl Default for PipelineTimer {
    fn default() -> Self {
        Self::new()
    }
}
