//! Cryptographic Audit Subsystem (Audit v1)
//! Compliant with Bible §8.9 (SP-20), §10, §14 and Invariant INV-AUD-001.

pub mod entry;
pub mod log;
pub mod sha256;
pub mod tests;

use crate::sync::spinlock::{LockRank, Spinlock};
pub use entry::{AuditEntry, AuditEventType};
pub use log::{AuditCheckpoint, AuditLog, AUDIT_EMERGENCY_RESERVE, MAX_AUDIT_ENTRIES};
pub use sha256::Sha256;
pub use tests::run_audit_tests;

/// Global append-only cryptographic audit log (lock order: CONSENT_BROKER -> POLICY_ENGINE -> AUDIT_LOG).
pub static AUDIT_LOG: Spinlock<AuditLog> =
    Spinlock::new_ranked(AuditLog::new(), LockRank::AuditLog, true);
