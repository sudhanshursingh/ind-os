//! Ind OS Integration Test Suite Library (`indus-testsuite`)
//!
//! Standards:
//! - REQ-QA-201 Groundwork
//! - INV-QA-001: Deterministic user journey execution
//! - INV-QA-002: Zero-leak soak cycling

#![no_std]

pub mod journeys;
pub mod soak;
pub mod types;

pub use journeys::UserJourneyRunner;
pub use soak::SoakHarness;
pub use types::{JourneyReport, JourneyStatus, SoakSummary};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_qa_001_002_all_journeys_and_100_cycle_soak() {
        let reports = UserJourneyRunner::run_all();
        assert_eq!(reports.len(), 5);
        for r in &reports {
            assert_eq!(r.status, JourneyStatus::Passed, "Journey {} ({}) failed", r.journey_id, r.name);
        }
        let soak = SoakHarness::run_cycles(100);
        assert!(soak.passed);
        assert_eq!(soak.completed_cycles, 100);
        assert_eq!(soak.leak_count, 0);
    }
}
