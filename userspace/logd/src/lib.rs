//! Ind OS Unified Log Bus & Diagnostics (`indus-logd`)
//!
//! Standards:
//! - REQ-USE-204: Unified log bus, redaction filters, `why` command
//! - INV-LOG-001: Privacy redaction guarantee
//! - INV-LOG-002: Explainability & root cause reconstruction

#![no_std]

pub mod bus;
pub mod filter;
pub mod types;
pub mod why;

pub use bus::LogBus;
pub use filter::RedactionFilter;
pub use types::{
    DiagnosticCause, DiagnosticRecord, LogLevel, LogMessage, StoredLogEntry,
    MAX_DIAGNOSTIC_RECORDS, MAX_LOG_CAPACITY, MAX_LOG_MESSAGE_LEN,
};
pub use why::WhyExplanationEngine;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_log_001_002_redaction_and_why_engine() {
        let mut bus = LogBus::new();
        bus.ingest(10, LogLevel::SecurityAudit, 1, 42, "auth failed token:0xdeadbeef secret:hunter2 ok");
        let entry = bus.latest_entry().unwrap();
        let text = entry.message.as_str();
        assert!(!text.contains("deadbeef"));
        assert!(!text.contains("hunter2"));
        assert!(text.contains("token:[REDACTED]"));
        assert!(text.contains("secret:[REDACTED]"));

        let mut why = WhyExplanationEngine::new();
        why.record_failure(42, "vfs-indfs", DiagnosticCause::PermissionDenied, "cap missing write", "grant WRITE cap");
        let rec = why.explain(42).unwrap();
        assert_eq!(rec.service_name, "vfs-indfs");
        assert_eq!(rec.cause, DiagnosticCause::PermissionDenied);
        assert!(why.explain(999).is_none());
    }
}
